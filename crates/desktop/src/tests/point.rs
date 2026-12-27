use super::*;
use crate::{agent, capture::shot::Shot, providers::Model};
use std::sync::{Arc,Mutex};

struct Screen {
    area: Area,
    icons: Vec<Node>,
    hidden: bool,
    picture: bool,
}
fn icon(name: &str, x: f64) -> Node {
    Node { rect: Some([x, -217.5, 48., 48.]), ..Node::new("", "icon", name, "") }
}
impl Desktop for Screen {
    fn attach(&mut self, _: Option<&str>) -> Result<()> {
        assert_eq!(self.area, Area::Screen, "a named desktop area needs no window");
        Ok(())
    }
    fn app(&self) -> String { String::new() }
    fn read(&mut self) -> Result<Vec<Node>> { Ok(vec![]) }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { panic!("acted in an app") }
    fn open(&mut self, _: &str) -> Result<()> { panic!("opened an app") }
    fn click_at(&mut self, _: f64, _: f64, _: bool) -> Result<()> { panic!("clicked") }
    fn landmarks(&self, area: Area) -> Result<Vec<Node>> {
        if self.area == Area::Screen && area != Area::Screen { return Ok(vec![]); }
        assert_eq!(area, self.area);
        if self.hidden { Err("The Dock is hidden.".into()) } else { Ok(self.icons.clone()) }
    }
    fn pictured(&mut self) -> bool { self.picture }
    fn capture(&mut self, _: bool) -> Result<Shot> {
        assert!(self.picture);
        Ok(Shot { rect: [-1200., -400., 600., 300.], size: (1200, 600), jpeg: vec![1], ..Default::default() })
    }
    fn words(&mut self, _: &Shot) -> Vec<(String, [f64;4])> { vec![("Petal".into(), [-900., -280., 20., 16.])] }
}

fn screen(area: Area) -> Screen {
    Screen { area, icons: vec![icon("Silver Finch", -940.5), icon("Finches", -800.)], hidden: false, picture: area == Area::Screen }
}

fn run(desk: Screen, request: &str, model: Option<&mut dyn Model>) -> (agent::Outcome, Vec<Value>) {
    #[cfg(feature = "realtime")]
    let mut s = Session::new(Box::new(crate::browser::hybrid::Hybrid::new(Box::new(desk))), true);
    #[cfg(not(feature = "realtime"))]
    let mut s = Session::new(Box::new(desk), true);
    let log = Arc::new(Mutex::new(vec![]));
    s.show = Show::recorded(log.clone());
    let out = if let Some(m) = model { agent::run(&mut s, &Allow, request, m) }
        else { crate::cli::run::route(&mut s, &Allow, request, None, "local", &[], None, false) }.unwrap();
    let events = log.lock().unwrap();
    assert!(events.iter().all(|(_,v)| matches!(v["ev"].as_str(), Some("status" | "draw" | "end"))));
    assert_eq!(events.last().unwrap().1["ev"], "end");
    (out, events.iter().filter(|(_,v)| v["ev"] == "draw").map(|(_,v)| v["shapes"][0].clone()).collect())
}

#[test]
fn only_local_changes_claim_a_retry_ticket() {
    let mut s = Session::new(Box::new(screen(Area::Dock)), true);
    let path = std::env::temp_dir().join(format!("local-claim-{}", std::process::id()));
    s.ticket = Some(path.clone());
    s.needs_access = true;
    for text in ["delete the blue file", "clear the field", "remember to open the drawer"] {
        let _ = crate::cli::run::route(&mut s, &Allow, text, None, "local", &[], None, false);
        assert!(s.ticket.is_some() && !path.exists(), "{text}");
    }
    s.memory.command_with_ticket("forget that I like tea", &mut s.ticket).unwrap();
    assert!(s.ticket.is_some() && !path.exists());
    s.memory.command_with_ticket("forget everything", &mut s.ticket).unwrap();
    assert!(s.ticket.is_none() && path.exists());
    s.ticket = Some(path.clone());
    assert!(crate::cli::run::route(&mut s, &Allow, "forget everything", None, "local", &[], None, false).is_err());
    s.spoken = true;
    s.needs_access = false;
    s.doubted = true;
    s.hearings = vec!["where is the collar on my dog".into()];
    let result = agent::point::try_show(&mut s, &Allow, false, |_, _| Ok("think to me".into()));
    assert_eq!(result.err().as_deref(), Some("Request already stopped."));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn only_one_runner_can_claim_a_request() {
    let path = std::env::temp_dir().join(format!("openfall-claim-{}", std::process::id()));
    let mut s = Session::new(Box::new(screen(Area::Dock)), true);
    s.ticket = Some(path.clone());
    assert!(s.claim().is_ok() && s.claim().is_ok());
    let mut other = Session::new(Box::new(screen(Area::Dock)), true);
    other.ticket = Some(path.clone());
    for _ in 0..2 { assert!(other.claim().is_err()); }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn missing_access_precedes_even_a_local_match() {
    let mut s = Session::new(Box::new(screen(Area::Dock)), true);
    s.show = Show::recorded(Default::default());
    s.needs_access = true;
    for heard in [true, false] {
        let out = crate::cli::run::route(&mut s, &Allow, "Where is Silver Finch in my Dock?", None, "local", &[], None, heard);
        assert!(out.err().unwrap().contains("Accessibility") && s.last_mark.is_none());
    }
    s.needs_access = false;
    let out = crate::cli::run::route(&mut s, &Allow, "Where is Silver Finch in my Dock?", None, "local", &[], None, false).unwrap();
    assert!(out.ok && s.last_mark.is_some());
}

#[test]
fn a_rectangle_without_an_overlay_is_not_a_mark() {
    let mut s = Session::new(Box::new(screen(Area::Dock)), true);
    let out = crate::cli::run::route(&mut s, &Allow, "Okay, where is the Silver Finch in my Dock?", None, "local", &[], None, false).unwrap();
    assert!(!out.ok && out.message.contains("mark") && s.last_mark.is_none() && s.receipts.is_empty());
}

#[test]
fn pointing_outside_windows_is_local_even_with_nothing_attached() {
    for (request, area) in [
        ("Okay, where is the Silver Finch in my Dock?", Area::Dock),
        ("Point where Silver Finch is in my Dock", Area::Dock),
        ("Show me Silver Finch in my Dock—don’t double-click it", Area::Dock),
        ("Can you point where is finch in my dock?", Area::Dock),
        ("In my Dock, show me the Finch icon", Area::Dock),
        ("Show me Silver Finch in the window behind this one", Area::Screen),
        ("Show me the Finch icon on the Dock", Area::Dock),
        ("please circle the Dock icon for Finch", Area::Dock),
        ("point at Finch in my menu bar", Area::Menu),
        ("where's Silver Finch on the desktop?", Area::Desktop),
        ("Highlight Finch in the menubar", Area::Menu),
        ("show me where the Finch icon is in the dock", Area::Dock),
    ] {
        let (out, shapes) = run(screen(area), request, None);
        assert!(out.ok, "{request}: {}", out.message);
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0]["rect"], json!([-940.5, -217.5, 48., 48.]));
        assert_eq!(shapes[0]["locate"], true);
        assert!(shapes[0]["text"].as_str().unwrap().contains("finch"));
    }
}

#[test]
fn pointing_at_a_hidden_missing_or_ambiguous_icon_stops_there() {
    for (request, reason) in [("where is Finch in my Dock", "hidden"), ("point to Fin in the Dock", "don't see"), ("show me Finch on my Dock", "Several")] {
        let mut d = screen(Area::Dock);
        d.hidden = reason == "hidden";
        d.icons.push(icon("Gold Finch", -700.));
        let (out, shapes) = run(d, request, None);
        assert!(!out.ok && out.message.contains(reason) && shapes.is_empty(), "{}", out.message);
    }
}

struct Eye(&'static str, usize);
impl Model for Eye {
    fn label(&self) -> String { "Eye".into() }
    fn sees(&self) -> bool { true }
    fn see(&mut self, s: &Shot) -> bool { assert_eq!(s.size, (1200,600)); true }
    fn turn(&mut self, prompt: &str, _: &dyn Gate, stream: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.1 += 1;
        assert_eq!(self.1, 1);
        assert!(prompt.contains("1200x600"));
        stream(self.0);
        Ok(self.0.into())
    }
}

#[test]
fn pointing_uses_global_ocr_bounds_or_converts_the_exact_picture_once() {
    let mut eye = Eye("point_at 399 199", 0);
    let (out, shapes) = run(screen(Area::Screen), "circle Petal", Some(&mut eye));
    assert_eq!(eye.1, 0);
    assert!(out.ok);
    assert_eq!(shapes[0]["rect"], json!([-900., -280., 20., 16.]));
    let (out, shapes) = run(screen(Area::Screen), "highlight the purple star", Some(&mut eye));
    assert!(out.ok);
    assert_eq!(shapes[0]["rect"], json!([-1016.25, -316.25, 32., 32.]));
}

#[test]
fn pointing_does_not_interpret_commands_or_out_of_bounds_pixels() {
    for reply in ["open \"Pebble\"", "key ctrl+f3", "click_at 50 50", "point_at 4 7\nclick 1", "point_at 1200 4", "point_at NaN 5", "point #17", "none"] {
        let (out, shapes) = run(screen(Area::Screen), "point out the purple star", Some(&mut Eye(reply, 0)));
        assert!(!out.ok && shapes.is_empty(), "{reply}");
    }
}

#[test]
fn pointing_does_not_start_an_app_from_partial_speech() {
    struct All;
    impl agent::opening::Names for All { fn app(&self, _: &str) -> bool { true } }
    for said in ["Show me the Flint app, don't open it", "In Flint, point at Save", "Show me the Flint app and"] {
        assert!(agent::early::split(said, false, &All).done.is_empty());
    }
}

#[test]
fn only_showing_reads_surfaces_and_missing_marks_expire() {
    struct Fading(std::cell::Cell<bool>);
    impl Desktop for Fading {
        fn attach(&mut self, _: Option<&str>) -> Result<()> { panic!() }
        fn app(&self) -> String { String::new() }
        fn read(&mut self) -> Result<Vec<Node>> { panic!() }
        fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> { panic!() }
        fn open(&mut self, _: &str) -> Result<()> { panic!() }
        fn landmarks(&self, area: Area) -> Result<Vec<Node>> {
            assert_eq!(area, Area::Dock);
            Ok(if self.0.replace(true) { vec![] } else { vec![icon("Finch", 25.)] })
        }
    }
    let mut s = Session::new(Box::new(Fading(false.into())), true);
    s.user_request = "Move this to my desktop".into();
    assert!(s.surface_rows("Move this to my desktop").is_empty());
    s.user_request = "Point at the Dock icons".into();
    assert_eq!(s.surface_rows("Point at the Dock icons").len(), 1);
    let step = crate::engine::lines::parse("point #1").unwrap().unwrap().step(&|_,_| unreachable!()).unwrap();
    assert!(s.run(&step, &Allow).unwrap_err().contains("missing"));
}

#[test]
fn a_guess_waits_for_confirmation_and_keeps_the_literal_target() {
    let mut s = Session::new(Box::new(screen(Area::Menu)), true);
    s.spoken = true;
    s.doubted = true;
    s.user_request = "point at a collar in my dog".into();
    // A Dock read on this desktop would panic.
    let done = agent::point::try_show(&mut s, &Allow, true, |_, _| Ok("think not for me".into())).unwrap();
    assert!(done.is_some() && s.last_mark.is_none());
    let mut s = Session::new(Box::new(screen(Area::Dock)), true);
    s.spoken = true;
    s.user_request = "point at a collar in my dog".into();
    let literal = agent::point::target(&s.user_request).unwrap();
    assert!(agent::point::heard(&mut s, &Allow, true) == Some(literal));
    s.needs_access = true;
    let result = crate::cli::run::route(&mut s, &Allow, "In my dog, where is Silver Finch?", None, "local", &[], None, false);
    assert!(result.err().unwrap().contains("Accessibility"));
}

#[test]
fn literal_places_follow_the_original_request() {
    for text in ["where is the summary in my doc", "where is the collar on my dog"] {
        let mut s = Session::new(Box::new(screen(Area::Dock)), true);
        s.spoken = true;
        s.user_request = text.into();
        assert!(!s.show_only());
        assert!(agent::point::heard(&mut s, &Allow, false).is_none());
        let out = crate::cli::run::route(&mut s, &Allow, text, None, "local", &[], None, false);
        assert!(!out.is_ok_and(|o| o.message.contains("match there")));
        assert_eq!(s.user_request, text);
    }
}

#[test]
fn spoken_places_need_a_unique_label_in_the_right_place() {
    for (area, text, yes) in [
        (Area::Dock, "In my dog, where is the Silver Finch?", true),
        (Area::Dock, "Where is Silver Finch in the doc?", true),
        (Area::Menu, "Point at Silver Finch in the menu bear", true),
        (Area::Desktop, "On my desk top, where is Silver Finch?", true),
        (Area::Dock, "In my dog, where is the Finch?", false),
        (Area::Dock, "Where is the missing item in my dog?", false),
    ] {
        let mut s = Session::new(Box::new(screen(area)), true);
        s.show = Show::recorded(Default::default());
        s.spoken = true;
        s.hearings = vec![text.into()];
        let out = crate::cli::run::route(&mut s, &Allow, text, None, "local", &[], None, false);
        assert_eq!((out.is_ok_and(|r| r.ok), s.last_mark.is_some()), (yes,yes), "{text}");
    }
    for text in ["Open Silver Finch in my dog", "where is my dog", "where is Finch in my dog house", "where is the dog in my yard"] {
        assert!(agent::point::spoken_place(text).is_none(), "{text}");
    }
}

#[test]
fn local_hearing_dock_after_garbled_point() {
    let mut s = Session::new(Box::new(screen(Area::Dock)), true);
    s.hearings = vec!["Finch in my dog. Can you point it?".into(), "Finch in my dock then point".into()];
    let log = Arc::new(Mutex::new(vec![]));
    s.show = Show::recorded(log.clone());
    let out = crate::cli::run::route(&mut s, &Allow, "Finch in my dog. Canvas point it?", None, "local", &[], None, false).unwrap();
    assert!(out.ok);
    assert!(log.lock().unwrap().iter().any(|(_, v)| v["ev"] == "draw"));
}
