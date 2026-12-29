use super::*;

#[test]
fn click_at_needs_a_screenshot_and_maps_its_pixels() {
    let st = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&st);
    assert!(s.thin());
    let e = s.run(&Step::ClickAt { x: 10, y: 10, label: "Play".into() }, &Allow).unwrap_err();
    assert!(e.contains("look first"), "{e}");
    let v = s.run(&Step::Look, &Allow).unwrap();
    assert!(v["screenshot"].as_str().unwrap().starts_with("400x200"));
    assert!(s.take_image().is_some() && s.take_image().is_none(), "the image goes to the model once");
    let v = s.run(&Step::ClickAt { x: 100, y: 60, label: "Play".into() }, &Allow).unwrap();
    assert_eq!(v["verified"], true);
    let (x, y, borrow) = st.borrow().clicks[0];
    // 400x200 image over a 200x100 point window at (100, 50).
    assert!((x - 150.25).abs() < 1e-9 && (y - 80.25).abs() < 1e-9 && !borrow, "{x},{y}");
    assert!(s.run(&Step::ClickAt { x: 400, y: 10, label: String::new() }, &Allow).unwrap_err().contains("outside"));
    s.drop_large_buffers();
    assert!(s.take_image().is_none());
    assert!(s.run(&Step::ClickAt { x: 100, y: 60, label: "Play".into() }, &Allow).unwrap_err().contains("look first"));
}

#[test]
fn click_at_borrows_the_pointer_only_when_a_background_click_did_nothing() {
    let st = Rc::new(RefCell::new(CanvasState { ignores_background: true, ..Default::default() }));
    let mut s = canvas(&st);
    s.run(&Step::Look, &Allow).unwrap();
    let v = s.run(&Step::ClickAt { x: 40, y: 40, label: "Play".into() }, &Allow).unwrap();
    assert_eq!(v["verified"], true);
    assert!(v["note"].as_str().unwrap().contains("pointer"));
    let clicks: Vec<bool> = st.borrow().clicks.iter().map(|c| c.2).collect();
    assert_eq!(clicks, vec![false, true]);
}

#[test]
fn the_persons_pointer_is_not_used_where_our_own_works() {
    let run = |own: Option<bool>, first: bool| {
        let st = Rc::new(RefCell::new(CanvasState { own_mouse: own, ..Default::default() }));
        let mut s = canvas(&st);
        if first {
            s.run(&Step::Look, &Allow).unwrap();
            s.run(&Step::ClickAt { x: 40, y: 40, label: "Play".into() }, &Allow).unwrap();
            st.borrow_mut().clicks.clear();
        }
        // From here on a click shows nothing.
        st.borrow_mut().ignores_background = true;
        s.run(&Step::Look, &Allow).unwrap();
        let v = s.run(&Step::ClickAt { x: 200, y: 120, label: "Play".into() }, &Allow).unwrap();
        let clicks: Vec<bool> = st.borrow().clicks.iter().map(|c| c.2).collect();
        (v["verified"] == true, clicks)
    };
    assert_eq!(run(Some(true), false), (false, vec![false]), "a known app: one click, never two");
    assert_eq!(run(Some(false), false), (true, vec![false, true]), "an app that ignores ours gets theirs");
    assert_eq!(run(Some(false), true), (false, vec![false]), "it reacted before, so it does take ours");
}

#[test]
fn a_drag_borrows_the_pointer_only_from_an_app_that_ignores_ours() {
    for (own, times) in [(Some(true), 1), (Some(false), 2), (None, 1)] {
        let st = Rc::new(RefCell::new(CanvasState { own_mouse: own, ignores_background: true, ..Default::default() }));
        let mut s = canvas(&st);
        s.run(&Step::Look, &Allow).unwrap();
        let _ = s.run(&Step::GestureAt { kind: Gesture::Drag, at: (100, 60), to: Some((200, 60)), label: "Knight".into() }, &Allow);
        assert_eq!(st.borrow().gestures.len(), times, "{own:?}");
        assert!(!st.borrow().lent, "given back");
    }
}

#[test]
fn click_at_refuses_when_the_target_changed_since_the_screenshot() {
    let st = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&st);
    s.run(&Step::Look, &Allow).unwrap();
    // Something new appears right where the model wants to click.
    st.borrow_mut().lit.extend([(4, 4), (5, 4), (4, 5), (5, 5)]);
    let e = s.run(&Step::ClickAt { x: 90, y: 90, label: "Play".into() }, &Allow).unwrap_err();
    assert!(e.contains("changed where"), "{e}");
    assert!(st.borrow().clicks.is_empty(), "nothing was clicked");
}

#[test]
fn click_at_on_a_risky_control_asks_and_a_denial_clicks_nothing() {
    let st = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&st);
    s.run(&Step::Look, &Allow).unwrap();
    let gate = Ask::new(false);
    // The model calls it harmless; the element under the point says otherwise.
    let e = s.run(&Step::ClickAt { x: 380, y: 20, label: "OK".into() }, &gate).unwrap_err();
    assert!(e.starts_with("Denied"), "{e}");
    assert!(gate.1.borrow()[0].contains("Delete saved game"));
    assert!(st.borrow().clicks.is_empty());
}

/// A model that takes screenshots: records how many it was given per turn.
struct Seeing {
    replies: Vec<&'static str>,
    prompts: Rc<RefCell<Vec<String>>>,
    seen: Rc<RefCell<Vec<(u32, u32)>>>,
}
impl crate::providers::Model for Seeing {
    fn label(&self) -> String {
        "seeing".into()
    }
    fn sees(&self) -> bool {
        true
    }
    fn see(&mut self, shot: &crate::capture::shot::Shot) -> bool {
        self.seen.borrow_mut().push(shot.size);
        true
    }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.prompts.borrow_mut().push(user.to_owned());
        let reply = self.replies.remove(0);
        on_text(reply);
        Ok(reply.into())
    }
}

#[test]
fn agent_starts_with_a_screenshot_when_the_app_draws_its_own_controls() {
    let st = Rc::new(RefCell::new(CanvasState::default()));
    let prompts = Rc::new(RefCell::new(vec![]));
    let seen = Rc::new(RefCell::new(vec![]));
    let mut model = Seeing {
        replies: vec!["click_at 100 60 \"Play\"\n", "done \"Started the game\""],
        prompts: prompts.clone(),
        seen: seen.clone(),
    };
    let mut s = Session::new(Box::new(Canvas(st.clone())), true);
    let out = crate::agent::run(&mut s, &Allow, "start the game", &mut model).unwrap();
    assert!(out.ok, "{}", out.message);
    let p = prompts.borrow();
    assert!(p[0].contains("few readable controls") && p[0].contains("400x200 pixels"), "{}", p[0]);
    assert!(p[1].contains("✓ Click \"Play\" — verified"), "{}", p[1]);
    // The next step by position needs the new screen: it comes without a turn spent on asking.
    assert!(p[1].contains("Screenshot attached"), "{}", p[1]);
    assert_eq!(p.len(), 2);
    assert_eq!(*seen.borrow(), vec![(400, 200), (400, 200)]);
}

#[test]
fn click_at_goes_straight_to_the_pointer_where_background_clicks_do_not_exist() {
    let st = Rc::new(RefCell::new(CanvasState { no_background: true, ..Default::default() }));
    let mut s = canvas(&st);
    s.run(&Step::Look, &Allow).unwrap();
    let v = s.run(&Step::ClickAt { x: 40, y: 40, label: "Play".into() }, &Allow).unwrap();
    assert_eq!(v["verified"], true);
    let clicks: Vec<bool> = st.borrow().clicks.iter().map(|c| c.2).collect();
    assert_eq!(clicks, vec![true]);
}

/// An empty desktop: no window to read until the agent opens an app.
#[test]
fn agent_can_start_from_an_empty_desktop() {
    #[derive(Default)]
    struct Empty(bool);
    impl Desktop for Empty {
        fn attach(&mut self, _: Option<&str>) -> Result<()> {
            if self.0 { Ok(()) } else { Err("No app window to work in. Open an app first.".into()) }
        }
        fn app(&self) -> String {
            if self.0 { "Safari".into() } else { String::new() }
        }
        fn read(&mut self) -> Result<Vec<Node>> {
            if self.0 { Ok(vec![Node::new("a", "textfield", "Address", "")]) } else { Err("The app has no open window".into()) }
        }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> {
            Ok(())
        }
        fn open(&mut self, _: &str) -> Result<()> {
            self.0 = true;
            Ok(())
        }
    }
    let prompts = Rc::new(RefCell::new(vec![]));
    let mut model = Script { replies: vec!["open \"Safari\"\n", "done \"Opened Safari\""], prompts: prompts.clone() };
    let mut s = Session::new(Box::<Empty>::default(), true);
    let out = crate::agent::run(&mut s, &Allow, "open safari", &mut model).unwrap();
    assert!(out.ok, "{}", out.message);
    assert!(prompts.borrow()[0].contains("no app window is open"));
    assert!(prompts.borrow()[1].contains("✓ Open Safari"), "{}", prompts.borrow()[1]);

    // A direct command that opens something works from an empty desktop too.
    let mut s = Session::new(Box::<Empty>::default(), true);
    let out = crate::agent::run_local(&mut s, &Allow, &[r#"open "Safari""#.into()]).unwrap();
    assert!(out.ok, "{}", out.message);
}

/// "Delete saved game" stands where x is over 250, and the app takes no click but the person's own.
#[test]
fn what_was_allowed_by_position_goes_out_once() {
    let st = Rc::new(RefCell::new(CanvasState { own_mouse: Some(false), ignores_background: true, ..Default::default() }));
    let (mut s, yes) = (canvas(&st), Ask::new(true));
    for (time, theirs) in [(1, false), (2, true)] {
        s.run(&Step::Look, &Allow).unwrap();
        let v = s.run(&Step::ClickAt { x: 340, y: 60, label: "Delete saved game".into() }, &yes).unwrap();
        assert_eq!((yes.1.borrow().len(), st.borrow().clicks.last().unwrap().2, st.borrow().clicks.len()), (time, theirs, time), "{v}");
        assert_eq!(v["verified"], theirs);
    }
    let st = Rc::new(RefCell::new(CanvasState { own_mouse: Some(false), ignores_background: true, ..Default::default() }));
    let (mut s, yes) = (canvas(&st), Ask::new(true));
    for time in 1..3 {
        s.run(&Step::Look, &Allow).unwrap();
        s.run(&Step::GestureAt { kind: Gesture::Drag, at: (340, 60), to: Some((380, 60)), label: "Delete saved game".into() }, &yes).unwrap();
        assert_eq!((yes.1.borrow().len(), st.borrow().gestures.len(), st.borrow().lit.len()), (time, time, time - 1));
        assert!(!st.borrow().lent, "given back");
    }
}

#[test]
fn gesture_without_own_gestures_goes_out_once() {
    let st = Rc::new(RefCell::new(CanvasState { own_mouse: Some(false), ignores_background: true, no_own_gestures: true, ..Default::default() }));
    let mut s = canvas(&st);
    s.run(&Step::Look, &Allow).unwrap();
    let v = s.run(&Step::GestureAt { kind: Gesture::DoubleClick, at: (100, 60), to: None, label: "Item".into() }, &Allow).unwrap();
    assert_eq!((v["verified"].as_bool(), st.borrow().gestures.len()), (Some(false), 1), "{v}");

    let st = Rc::new(RefCell::new(CanvasState { own_mouse: Some(false), ignores_background: true, ..Default::default() }));
    let mut s = canvas(&st);
    s.run(&Step::Look, &Allow).unwrap();
    let v = s.run(&Step::GestureAt { kind: Gesture::DoubleClick, at: (100, 60), to: None, label: "Item".into() }, &Allow).unwrap();
    assert_eq!((v["verified"].as_bool(), st.borrow().gestures.len()), (Some(false), 2), "{v}");
}

/// A list that draws itself: rows of irregular strokes, `down` of them pushed further down, and a dialog over it.
#[derive(Clone, Copy, Default)]
struct Rows { down: usize, alike: bool, dialog: bool }
fn rows_drawn(rows: Rows) -> crate::capture::shot::Thumb {
    let mut px = vec![250u8; 400 * 250];
    for (row, x) in (0..19usize).flat_map(|row| (40..160usize).map(move |x| (row, x))) {
        let mut word = (x * 7919 + if rows.alike { 0 } else { row * 104_729 } + 1) as u64;
        for _ in 0..2 { word ^= word << 13; word ^= word >> 7; word ^= word << 17; }
        if word % 5 < 2 { for y in 0..4 { let y = 6 + (row + rows.down) * 12 + y; if y < 250 { px[y * 400 + x] = 40; } } }
    }
    if rows.dialog { for y in 60..180 { px[y * 400 + 20..y * 400 + 380].fill(120); } }
    crate::capture::shot::Thumb { w: 400, h: 250, px }
}
/// What it shows from the first look on, what from so many looks later, and what was clicked.
struct Feed { first: Rows, then: Rows, after: usize, looks: usize, hits: fn(f64, f64) -> &'static str, clicks: Rc<RefCell<Vec<(f64, f64)>>> }
impl Desktop for Feed {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Feed".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![Node::new("w", "image", "", "")]) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn own_mouse(&self) -> Option<bool> { Some(true) }
    fn capture(&mut self, full: bool) -> Result<Shot> {
        self.looks += 1;
        let mut thumb = rows_drawn(if self.looks > self.after { self.then } else { self.first });
        if !self.clicks.borrow().is_empty() { thumb.px[..4000].fill(0); }
        Ok(Shot { jpeg: if full { vec![1] } else { vec![] }, size: if full { (1200, 750) } else { (0, 0) }, rect: [0., 0., 1200., 750.], thumb, ..Default::default() })
    }
    fn hit(&mut self, x: f64, y: f64) -> Option<Node> { Some(Node::new("", "text", (self.hits)(x, y), "")) }
    fn click_at(&mut self, x: f64, y: f64, _: bool) -> Result<()> { self.clicks.borrow_mut().push((x, y)); Ok(()) }
}

/// The model aims at a row of the screenshot. Until the press the list may get another row on top,
/// even while the pointer is on its way: the click goes to where that row is by then, or nowhere.
#[test]
fn a_click_by_position_goes_after_what_moved_and_never_into_something_else() {
    let one = Rows { down: 1, ..Default::default() };
    let click = |first: Rows, then: Rows, after: usize, slow: bool, hits: fn(f64, f64) -> &'static str| {
        let clicks = Rc::new(RefCell::new(vec![]));
        let mut s = Session::new(Box::new(Feed { first, then, after, looks: 0, hits, clicks: clicks.clone() }), true);
        s.observe(None, &Allow).unwrap();
        s.run(&Step::Look, &Allow).unwrap();
        if slow { s.show = Show::unseen(); }
        // The third stroke of row eight: 306 of 750 points down.
        let v = s.run(&Step::ClickAt { x: 240, y: 310, label: "Row 8".into() }, &Allow);
        let all = clicks.borrow().clone();
        (v, all)
    };
    let at = |all: &[(f64, f64)]| all.iter().map(|(x, y)| (x.round() as i64, y.round() as i64)).collect::<Vec<_>>();
    let calm = |_, _| "Row 8";
    let (v, all) = click(Rows::default(), Rows::default(), 9, false, calm);
    assert!(v.is_ok() && at(&all) == [(241, 311)], "{v:?} {all:?}");
    // One more row on top, a row being 36 points high: before the step, and during the flight of the pointer.
    for (after, slow) in [(1, false), (2, true)] {
        let (v, all) = click(Rows::default(), one, after, slow, calm);
        assert!(v.is_ok() && at(&all) == [(241, 347)], "{after}: {v:?} {all:?}");
    }
    // What is there then is not what was there before: no click.
    let (v, all) = click(Rows::default(), one, 2, true, |_, y| if y > 330. { "Delete" } else { "Row 8" });
    assert!(v.unwrap_err().contains("Nothing was clicked") && all.is_empty());
    // All rows look the same, or something came on top of them.
    for then in [Rows { dialog: true, ..Default::default() }, Rows { dialog: true, down: 1, ..Default::default() }] {
        for (after, slow) in [(1, false), (2, true)] {
            let (v, all) = click(Rows::default(), then, after, slow, calm);
            assert!(v.unwrap_err().contains("Use look again") && all.is_empty());
        }
    }
}

/// A film editor that draws itself: a clip in its row, with small pictures of the film on it (`plain`: with
/// none), and the line that shows where the film is. From the second look on that line stands at `line`,
/// where the clip was cut as well: what comes after it is another clip. `lid`: a dialog lies over all of it.
struct Track { line: usize, plain: bool, lid: bool, looks: usize, clicks: Rc<RefCell<Vec<(f64, f64)>>> }
impl Desktop for Track {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Cutroom".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![Node::new("w", "image", "", "")]) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn own_mouse(&self) -> Option<bool> { Some(true) }
    fn capture(&mut self, full: bool) -> Result<Shot> {
        self.looks += 1;
        let (w, h) = (1280usize, 800usize);
        let mut img = crate::capture::shot::Rgb { w, h, px: vec![240; w * h * 3] };
        let mut fill = |x: usize, y: usize, wide: usize, high: usize, c: [u8; 3]| for y in y..y + high { for x in x..x + wide { img.px[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&c); } };
        let line = if self.looks > 1 { self.line } else { 102 };
        let mut clip = |from: usize, to: usize, c: [u8; 3]| {
            fill(from, 533, to - from, 56, c);
            if !self.plain { for x in (from..to.saturating_sub(12)).step_by(24) { fill(x, 545, 12, 30, [40, 70, 90]); } }
        };
        if line > 118 && line < 402 { clip(118, line, [230, 150, 70]); clip(line, 402, [30, 60, 50]); } else { clip(118, 402, [230, 150, 70]); }
        // The line has a head, and goes over the clip.
        fill(line - 5, 440, 12, 12, [200, 30, 30]);
        fill(line, 440, 2, 300, [200, 30, 30]);
        if self.looks > 1 && self.lid { fill(140, 300, 900, 400, [90, 90, 90]); }
        if !self.clicks.borrow().is_empty() { fill(0, 0, 1280, 40, [0, 0, 0]); }
        let mut shot = img.shot([0., 0., w as f64, h as f64], true)?;
        if !full { shot.jpeg = vec![]; }
        Ok(shot)
    }
    fn hit(&mut self, _: f64, _: f64) -> Option<Node> { None }
    fn click_at(&mut self, x: f64, y: f64, _: bool) -> Result<()> { self.clicks.borrow_mut().push((x, y)); Ok(()) }
}

/// The step before cut the clip close to where it is to be clicked. What is to be clicked is still there.
#[test]
fn what_lies_beside_the_point_may_change() {
    let cut = |line: usize, plain: bool, lid: bool| {
        let clicks = Rc::new(RefCell::new(vec![]));
        let mut s = Session::new(Box::new(Track { line, plain, lid, looks: 0, clicks: clicks.clone() }), true);
        s.observe(None, &Allow).unwrap();
        s.run(&Step::Look, &Allow).unwrap();
        let v = s.run(&Step::ClickAt { x: 260, y: 561, label: "Sunset clip at its middle".into() }, &Allow);
        let all = clicks.borrow().iter().map(|(x, y): &(f64, f64)| (x.round() as i64, y.round() as i64)).collect::<Vec<_>>();
        (v, all)
    };
    for line in [276, 280, 300, 800] {
        let (v, all) = cut(line, false, false);
        assert!(v.is_ok() && all.len() == 1 && (all[0].0 - 260).abs() < 3, "{line}: {v:?} {all:?}");
    }
    // Something lies over it, or another clip is there now. And where nothing can be recognised, a change close by counts.
    for (line, plain, lid) in [(280, false, true), (200, false, false), (276, true, false)] {
        let (v, all) = cut(line, plain, lid);
        assert!(v.as_ref().is_err_and(|e| e.contains("Use look again")) && all.is_empty(), "{line} {plain} {lid}: {v:?} {all:?}");
    }
}

/// A film editor whose films are listed, and whose rows for them are one drawn picture. `mine`: it takes what
/// Openfall's own mouse does. Nothing in the list tells that a film came into a row.
struct Films { mine: bool, clips: Rc<RefCell<Vec<(f64, f64)>>>, real: bool }
impl Desktop for Films {
    fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
    fn app(&self) -> String { "Cutroom".into() }
    fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
    fn read(&mut self) -> Result<Vec<Node>> {
        let at = |key: &str, role: &str, name: &str, r: [f64; 4]| Node { click: role == "button", rect: Some(r), ..Node::new(key, role, name, "") };
        Ok(vec![at("s", "listitem", "Sunset.mp4 00:08", [16., 200., 96., 54.]), at("t", "image", "", [0., 434., 960., 266.]), at("r", "button", "Razor", [200., 380., 60., 24.]), at("u", "button", "Undo", [270., 380., 60., 24.]), at("e", "button", "Export", [340., 380., 60., 24.])])
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
    fn own_mouse(&self) -> Option<bool> { Some(false) }
    fn lend(&mut self, real: bool) { self.real = real; }
    fn gesture(&mut self, _: Gesture, _: Point, to: Option<Point>, _: &dyn Gate) -> Result<()> { if self.mine || self.real { self.clips.borrow_mut().push(to.unwrap()); } Ok(()) }
    fn pictured(&mut self) -> bool { true }
    fn capture(&mut self, full: bool) -> Result<Shot> {
        let (w, h) = (960usize, 700usize);
        let mut img = crate::capture::shot::Rgb { w, h, px: vec![26; w * h * 3] };
        let mut fill = |x: usize, y: usize, wide: usize, high: usize, c: [u8; 3]| for y in y..y + high { for x in x..x + wide { img.px[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&c); } };
        for t in 0..3 { fill(98, 472 + t * 61, 862, 58, [46, 52, 64]); fill(0, 472 + t * 61, 98, 58, [40, 46, 58]); }
        fill(16, 200, 96, 54, [200, 90, 90]);
        for (x, y) in self.clips.borrow().iter() {
            let (x, y) = (*x as usize, 474 + (*y as usize - 472) / 61 * 61);
            fill(x, y, 280, 54, [70, 150, 210]);
            for i in (x + 4..x + 250).step_by(40) { fill(i, y + 20, 26, 28, [30, 160, 80]); }
        }
        let mut shot = img.shot([0., 0., w as f64, h as f64], true)?;
        if !full { shot.jpeg = vec![]; }
        Ok(shot)
    }
}

/// Dragged by its name into a drawn row: the picture says that it came there, where it lies is measured, and
/// it is not dropped a second time.
#[test]
fn a_drag_by_name_into_a_drawn_area_is_measured() {
    struct Sees(Script);
    impl crate::providers::Model for Sees {
        fn label(&self) -> String { self.0.label() }
        fn turn(&mut self, user: &str, gate: &dyn Gate, on: &mut dyn FnMut(&str) -> bool) -> Result<String> { self.0.turn(user, gate, on) }
        fn sees(&self) -> bool { true }
    }
    for mine in [true, false] {
        let (clips, prompts) = (Rc::new(RefCell::new(vec![])), Rc::new(RefCell::new(vec![])));
        let mut s = Session::new(Box::new(Films { mine, clips: clips.clone(), real: false }), true);
        let replies = vec!["drag 1 to 2", "done \"Sunset.mp4 is on Track 2.\"", "done \"Sunset.mp4 is on Track 2.\""];
        let out = crate::agent::run(&mut s, &Allow, "put Sunset.mp4 on Track 2", &mut Sees(Script { replies, prompts: prompts.clone() })).unwrap();
        let told = prompts.borrow().clone();
        assert!(out.ok && clips.borrow().len() == 1, "{mine}: {:?} {told:#?}", clips.borrow());
        assert!(told[1].contains("✓ Drag “Sunset.mp4 00:08”") && told[1].contains("A new screenshot") && told[1].contains("it lies at x 480 to 760 and y 535 to 589 now, its middle is 620 562"), "{mine}: {told:#?}");
    }
}

/// What the person said yes to is clicked where they saw it, or not at all.
#[test]
fn what_was_allowed_by_position_is_never_followed() {
    struct Thinks;
    impl Gate for Thinks {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { std::thread::sleep(Duration::from_millis(40)); Ok(()) }
    }
    // Nothing moves; one more row on top while they decide; and right after that.
    for (down, after, clicked) in [(0, 9, 1), (1, 2, 0), (1, 3, 0)] {
        let clicks = Rc::new(RefCell::new(vec![]));
        let mut s = Session::new(Box::new(Feed { first: Rows::default(), then: Rows { down, ..Default::default() }, after, looks: 0, hits: |_, _| "Row 8", clicks: clicks.clone() }), true);
        s.observe(None, &Allow).unwrap();
        s.run(&Step::Look, &Allow).unwrap();
        let v = s.run(&Step::ClickAt { x: 240, y: 310, label: "Delete saved game".into() }, &Thinks);
        assert_eq!(clicks.borrow().len(), clicked, "{after}: {v:?}");
        assert!(clicked == 1 || v.unwrap_err().contains("during approval"), "{after}");
    }
}

/// "Play" written beside the button: the hand goes to the button. Not from far away, not off another
/// control, and not when two have that name.
#[test]
fn a_point_beside_the_thing_it_names_means_that_thing() {
    struct Bar(Vec<Node>, Rc<RefCell<Vec<(f64, f64)>>>);
    impl Desktop for Bar {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Player".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(self.0.clone()) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn capture(&mut self, _: bool) -> Result<Shot> { Ok(Shot { jpeg: vec![1], size: (800, 400), rect: [0., 0., 800., 400.], thumb: crate::capture::shot::Thumb { w: 80, h: 40, px: vec![if self.1.borrow().is_empty() { 9 } else { 99 }; 3200] }, ..Default::default() }) }
        fn click_at(&mut self, x: f64, y: f64, _: bool) -> Result<()> { self.1.borrow_mut().push((x, y)); Ok(()) }
    }
    let button = |key: &str, name: &str, x: f64| { let mut n = Node::new(key, "button", name, ""); (n.click, n.rect) = (true, Some([x, 100., 60., 30.])); n };
    let press = |nodes: Vec<Node>, x: u32, y: u32, label: &str| {
        let clicks = Rc::new(RefCell::new(vec![]));
        let mut s = Session::new(Box::new(Bar(nodes, clicks.clone())), true);
        s.observe(None, &Allow).unwrap();
        s.run(&Step::Look, &Allow).unwrap();
        s.run(&Step::ClickAt { x, y, label: label.into() }, &Allow).unwrap();
        let at = clicks.borrow()[0];
        (at.0 as i64, at.1 as i64)
    };
    let bar = || vec![button("p", "Play", 100.), button("n", "Next", 200.)];
    assert_eq!(press(bar(), 130, 140, "play"), (130, 115), "just under it");
    assert_eq!(press(bar(), 110, 110, "Play"), (110, 110), "on it already");
    assert_eq!(press(bar(), 130, 200, "Play"), (130, 200), "too far to be meant");
    assert_eq!(press(bar(), 205, 105, "Play"), (205, 105), "on another control: that is for the check of what is there");
    assert_eq!(press(vec![button("p", "Play", 100.), button("q", "Play", 200.)], 180, 115, "Play"), (180, 115), "which one?");
}

/// A tick in a box is next to nothing of a window, and still the answer to a click. What only lights up
/// under the pointer is told apart from that, and what goes on by itself is no answer at all.
#[test]
fn small_answers_to_a_click_are_seen_at_once() {
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Does { Ticks, LightsUp, Nothing, Writes }
    /// What it does, whether a small clock runs in it, when it was clicked, and how often.
    struct Board { does: Does, clock: bool, begun: Instant, clicked: Rc<RefCell<Vec<Instant>>> }
    impl Desktop for Board {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Board".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![Node::new("w", "image", "", "")]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn own_mouse(&self) -> Option<bool> { Some(true) }
        fn click_at(&mut self, _: f64, _: f64, _: bool) -> Result<()> { self.clicked.borrow_mut().push(Instant::now()); Ok(()) }
        fn capture(&mut self, full: bool) -> Result<Shot> {
            let mut img = crate::capture::shot::Rgb { w: 1200, h: 750, px: vec![240; 1200 * 750 * 3] };
            let mut paint = |[x, y, w, h]: [usize; 4], to: u8| for j in y..y + h { for i in x..x + w { img.px[(j * 1200 + i) * 3..][..3].fill(to); } };
            let ms = self.begun.elapsed().as_millis() as usize;
            if self.clock { paint([1000 + ms / 10 % 40, 20, 14, 14], 0); }
            // The cursor of a text further down blinks.
            if ms / 90 % 2 == 0 { paint([300, 600, 2, 18], 0); }
            if self.clicked.borrow().first().is_some_and(|t| t.elapsed() > Duration::from_millis(15)) {
                match self.does {
                    Does::Ticks => paint([700, 400, 12, 12], 20),
                    Does::LightsUp => paint([90, 90, 30, 30], 200),
                    // The cursor in the field that was clicked.
                    Does::Writes => paint([40, 97, 2, 16], 0),
                    Does::Nothing => {}
                }
            }
            img.shot([0., 0., 1200., 750.], full)
        }
    }
    let press = |does, clock| {
        let clicked = Rc::new(RefCell::new(vec![]));
        let mut s = Session::new(Box::new(Board { does, clock, begun: Instant::now(), clicked: clicked.clone() }), true);
        s.observe(None, &Allow).unwrap();
        s.run(&Step::Look, &Allow).unwrap();
        std::thread::sleep(Duration::from_millis(35));
        let v = s.run(&Step::ClickAt { x: 105, y: 105, label: "Dark mode".into() }, &Allow).unwrap();
        let took = clicked.borrow()[0].elapsed().as_millis();
        assert_eq!(clicked.borrow().len(), 1);
        (v["verified"] == true, v["note"].as_str().unwrap_or_default().to_string(), took)
    };
    for (does, clock, sure, says, most) in [(Does::Ticks, false, true, "The screen changed", 330), (Does::Ticks, true, true, "The screen changed", 330), (Does::Writes, false, true, "The screen changed", 330),
        (Does::LightsUp, false, true, "Only what was clicked", 600), (Does::Nothing, false, false, "No visible change", 2500), (Does::Nothing, true, false, "No visible change", 2500)] {
        let (ok, note, took) = press(does, clock);
        assert!(ok == sure && note.contains(says) && took < most, "{does:?} {clock}: {ok} {note} {took} ms");
    }
}

/// A block of a page that only scripts make clickable is met with the mouse, so what counts is what is
/// there when the button goes down.
#[test]
fn a_block_is_clicked_where_it_is_by_then() {
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Now { Same, Moved, Gone, Covered }
    struct Page(Now, Rc<RefCell<Vec<(f64, f64)>>>, usize);
    impl Page {
        fn card(&self, now: bool) -> Node { let mut n = Node::new("c", "text", "Blue pen, pack of ten", ""); n.rect = Some([100., if now && self.0 == Now::Moved { 260. } else { 200. }, 200., 40.]); n }
    }
    impl Desktop for Page {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Firefox — Pens".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> {
            self.2 += 1;
            // It changes right after the step has read the page.
            let mut all = vec![self.card(self.2 > 2)];
            let banner = |key: &str, name: &str, layer| { let mut n = Node::new(key, "button", name, ""); (n.click, n.layer, n.rect) = (true, layer, Some([0., 150., 600., 200.])); n };
            if self.2 > 2 && self.0 == Now::Covered { all.push(banner("b", "Accept cookies", None)); }
            all.extend((0..self.1.borrow().len()).map(|i| Node::new(format!("n{i}"), "text", "In your cart", "")));
            Ok(all)
        }
        fn place(&mut self, _: usize) -> Option<Option<[f64; 4]>> { Some(if self.0 == Now::Gone { None } else { self.card(true).rect }) }
        fn hit(&mut self, _: f64, _: f64) -> Option<Node> { Some(Node::new("", "text", if self.0 == Now::Covered { "Accept cookies" } else { "Blue pen" }, "")) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn own_mouse(&self) -> Option<bool> { Some(true) }
        fn click_at(&mut self, x: f64, y: f64, _: bool) -> Result<()> { self.1.borrow_mut().push((x, y)); Ok(()) }
    }
    for (now, clicked, says) in [(Now::Same, Some((200., 220.)), ""), (Now::Moved, Some((200., 280.)), ""), (Now::Gone, None, "is gone from the screen. Nothing was clicked"), (Now::Covered, None, "is covered by \"Accept cookies\" now. Nothing was clicked")] {
        let clicks = Rc::new(RefCell::new(vec![]));
        let mut s = Session::new(Box::new(Page(now, clicks.clone(), 0)), true);
        s.observe(None, &Allow).unwrap();
        let v = s.run(&Step::Click { id: 1, expect: None }, &Allow);
        assert_eq!(clicks.borrow().first().copied(), clicked, "{now:?} {v:?}");
        match v { Ok(v) => assert_eq!(v["verified"], true, "{now:?} {v}"), Err(e) => assert!(!says.is_empty() && e.contains(says), "{now:?} {e}") }
    }
}

/// A film never holds still, and nothing is gained by waiting for its end. What is only sliding into
/// its place, or answers after a moment, is waited for as before.
#[test]
fn a_picture_that_moves_by_itself_is_not_waited_for() {
    struct Screen(Instant, fn(u64) -> usize);
    impl Desktop for Screen {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { "Player".into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { Ok(()) }
        fn capture(&mut self, _: bool) -> Result<Shot> {
            let (mut px, at) = (vec![9u8; 200 * 100], (self.1)(self.0.elapsed().as_millis() as u64));
            for y in 20..60 { px[y * 200 + at..y * 200 + at + 40].fill(200); }
            Ok(Shot { thumb: crate::capture::shot::Thumb { w: 200, h: 100, px }, ..Default::default() })
        }
    }
    let wait = |s: &mut Session, reply| { let t = Instant::now(); s.hold_still(reply, &Allow).unwrap(); t.elapsed().as_millis() };
    let film: fn(u64) -> usize = |ms| ms as usize / 15 % 150;
    let slides: fn(u64) -> usize = |ms| if ms < 300 { ms as usize / 15 } else { 20 };
    let answers: fn(u64) -> usize = |ms| match ms { 0..200 => ms as usize / 15, 200..900 => 14, 900..1100 => (ms - 700) as usize / 15, _ => 40 };
    std::thread::scope(|t| {
        t.spawn(|| for reply in [false, true] {
            let mut s = Session::new(Box::new(Screen(Instant::now(), film)), true);
            let (first, then) = (wait(&mut s, reply), wait(&mut s, reply));
            assert!(first < 800 && then < 300, "{reply}: {first} {then}");
        });
        t.spawn(|| {
            let mut s = Session::new(Box::new(Screen(Instant::now(), slides)), true);
            let first = wait(&mut s, false);
            assert!((300..700).contains(&first) && wait(&mut s, false) < 200, "{first}");
        });
        t.spawn(|| {
            let mut s = Session::new(Box::new(Screen(Instant::now(), answers)), true);
            let first = wait(&mut s, true);
            assert!((1100..1700).contains(&first), "the other side moves after 0.9 s: {first}");
        });
    });
}

/// A film editor in a browser, whose rows are one picture. A pressed button gets the focus there, which says
/// nothing of what it did: that is in the picture. A click on the picture takes the focus away, which is no more.
#[test]
fn where_the_window_is_a_picture_the_focus_tells_nothing() { film_editor(); }
/// And nobody waits for long there.
#[test]
fn in_a_picture_a_click_is_judged_in_time() {
    let took = film_editor();
    assert!(took < Duration::from_millis(900), "{took:?}");
}
fn film_editor() -> Duration {
    /// `cuts`: "Razor" has something to cut. `grid`: a click on the rows is answered there.
    struct Editor { name: &'static str, cuts: bool, grid: bool, own: bool, cut: bool, marked: bool, on: Option<&'static str>, lent: bool, clicks: Rc<RefCell<Vec<bool>>> }
    impl Desktop for Editor {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { Ok(()) }
        fn app(&self) -> String { self.name.into() }
        fn open(&mut self, _: &str) -> Result<()> { Ok(()) }
        fn own_mouse(&self) -> Option<bool> { Some(self.own) }
        fn pictured(&mut self) -> bool { true }
        fn lend(&mut self, on: bool) { self.lent = on; }
        fn read(&mut self) -> Result<Vec<Node>> {
            let button = |name: &str, x: f64| Node { click: true, focused: self.on == Some(name), rect: Some([x, 10., 80., 24.]), ..Node::new(name, "button", name, "") };
            Ok(vec![button("Razor", 20.), button("Play", 120.), Node { rect: Some([0., 100., 800., 300.]), ..Node::new("rows", "image", "Rows", "") }])
        }
        fn perform(&mut self, i: Option<usize>, _: &Op) -> Result<()> { if i == Some(0) { (self.on, self.cut) = (Some("Razor"), self.cuts); } Ok(()) }
        fn click_at(&mut self, _: f64, _: f64, sure: bool) -> Result<()> { self.clicks.borrow_mut().push(sure || self.lent); (self.on, self.marked) = (None, self.grid); Ok(()) }
        fn hit(&mut self, x: f64, y: f64) -> Option<Node> { self.read().ok()?.into_iter().find(|n| n.rect.is_some_and(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])) }
        fn capture(&mut self, full: bool) -> Result<Shot> {
            let mut img = crate::capture::shot::Rgb { w: 800, h: 400, px: vec![230; 800 * 400 * 3] };
            let mut paint = |[x, y, w, h]: [usize; 4], to: u8| for j in y..y + h { for i in x..x + w { img.px[(j * 800 + i) * 3..][..3].fill(to); } };
            paint([100, 200, 400, 40], 120);
            if self.cut { paint([298, 200, 4, 40], 0); }
            if self.marked { paint([600, 300, 30, 30], 0); }
            // The ring around what has the focus.
            if let Some(name) = self.on { let x = if name == "Razor" { 17 } else { 117 }; paint([x, 7, 86, 3], 40); paint([x, 34, 86, 3], 40); }
            img.shot([0., 0., 800., 400.], full)
        }
    }
    let editor = |cuts, grid, own| { let c = Rc::new(RefCell::new(vec![])); (Editor { name: "Editor", cuts, grid, own, cut: false, marked: false, on: None, lent: false, clicks: c.clone() }, c) };
    let razor = |cuts| {
        let mut s = Session::new(Box::new(editor(cuts, false, true).0), true);
        s.observe(None, &Allow).unwrap();
        s.run(&Step::Click { id: 1, expect: None }, &Allow).unwrap()
    };
    let v = razor(true);
    assert!(v["verified"] == json!(true) && v["note"].as_str().unwrap().starts_with("The picture changed"), "{v:?}");
    let v = razor(false);
    assert!(v["note"].as_str().unwrap().contains("nothing else in the window looks different"), "{v:?}");
    // In a drawing app nobody waits long, and what was seen is not forgotten: else "Undo" is pressed twice.
    let mut s = Session::new(Box::new(Editor { name: "Paint", ..editor(true, false, true).0 }), true);
    s.user_request = "draw two lines, then undo the second".into();
    s.observe(None, &Allow).unwrap();
    assert!(s.draws());
    let v = s.run(&Step::Click { id: 1, expect: None }, &Allow).unwrap();
    assert!(v["verified"] == json!(true) && v["note"].as_str().unwrap().starts_with("The picture changed"), "{v:?}");
    // On the rows: only the button lost its focus. The app took the click, so it is not made again with the real pointer.
    let rows = |grid, own| {
        let (mut e, clicks) = editor(false, grid, own);
        e.on = Some("Razor");
        let mut s = Session::new(Box::new(e), true);
        s.observe(None, &Allow).unwrap();
        s.run(&Step::Look, &Allow).unwrap();
        let begun = Instant::now();
        let v = s.run(&Step::ClickAt { x: 300, y: 330, label: "rows".into() }, &Allow).unwrap();
        let clicked = clicks.borrow().clone();
        (v["verified"] == json!(true), clicked.len(), begun.elapsed())
    };
    assert_eq!((rows(true, true).0, rows(true, true).1), (true, 1));
    let (seen, clicks, took) = rows(false, true);
    assert!(!seen && clicks == 1, "{seen} {clicks}");
    let (seen, clicks, _) = rows(false, false);
    assert!(!seen && clicks == 1, "{seen} {clicks}");
    took
}
