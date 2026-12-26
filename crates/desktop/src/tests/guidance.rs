use super::*;

#[test]
fn outbound_maps_mask_changes_and_keep_labels() {
    let mut s = notes();
    let text = format!("alice@example.org 0123456789 {} tail", "x".repeat(90));
    let change = s.run(&Step::Fill { id:1, text }, &Allow).unwrap();
    for map in [change, s.view()] {
        let data = map.to_string();
        assert!(data.contains("Note") && data.contains("[email]") && data.contains("[phone]"));
        assert!(!data.contains("alice") && !data.contains("tail"));
    }
    s.disclosure = crate::engine::disclosure::Disclosure::new("read email");
    assert!(s.rows()[0].contains("alice@example.org"));
}

#[test]
fn preview_is_scoped_and_never_dispatches() {
    let mut s = notes();
    let before = s.rows();
    let gate = Ask::new(false);
    let args = json!({"mode":"dry-run","steps":[{"op":"fill","id":1,"text":"test"},{"op":"click","id":3}]});
    let result = crate::mcp::call(&mut s, "act", &args, &gate).unwrap();
    assert_eq!(result["results"][1]["approval_required"], true);
    assert_eq!(result["all_verified"], false);
    assert!(s.mode == Mode::Run && gate.1.borrow().is_empty());
    s.observe(None, &Allow).unwrap();
    assert_eq!(before, s.rows());
    assert!(crate::mcp::call(&mut s, "act", &json!({"mode":"typo","steps":[{"op":"click","id":2}]}), &gate).is_err());
}

#[test]
fn guidance_waits_for_human_and_point_needs_no_approval() {
    struct Human(Rc<RefCell<CanvasState>>);
    impl Gate for Human {
        fn check(&self) -> Result<()> { Ok(()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { panic!() }
        fn sleep(&self, _: Duration) -> Result<()> { self.0.borrow_mut().changed = true; Ok(()) }
    }
    let state = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&state);
    let gate = Human(state.clone());
    s.approve = Approve::All;
    crate::agent::run_local(&mut s,&gate,&["point #1 \"here\"".into()]).unwrap();
    assert!(!state.borrow().changed);
    s.mode = Mode::Guide;
    let result = s.run(&Step::Click { id:1, expect:None }, &gate).unwrap();
    assert!(result["changes"].to_string().contains("Changed"));
    assert!(state.borrow().clicks.is_empty());
}

#[test]
fn zoom_uses_native_pixels_and_remaps_clicks() {
    let state = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&state);
    s.run(&Step::Look, &Allow).unwrap();
    let step = crate::agent::commands(&["zoom_at 20 10 60 40".into()]).unwrap()[0].step(&|_,_| unreachable!()).unwrap();
    s.run(&step, &Allow).unwrap();
    let crop = s.take_image().unwrap();
    assert_eq!(crop.size,(120,80));
    assert_eq!(crop.rect,[110.,55.,30.,20.]);
    assert_eq!(crate::capture::shot::jpeg_size(&crop.jpeg),Some(crop.size));
    assert!(s.run(&Step::ZoomAt([1,1,u32::MAX,2]), &Allow).is_err());
    s.run(&Step::ClickAt { x:0, y:0, label:"Play".into() }, &Allow).unwrap();
    assert_eq!(state.borrow().clicks[0], (110.125,55.125,false));
    s.run(&Step::Zoom(1), &Allow).unwrap();
    assert_eq!(s.take_image().unwrap().rect,[100.,50.,54.,54.]);
}

#[test]
fn badge_numbers_are_one_based_and_expire() {
    let mut s = notes();
    for phrase in ["number", "show numbers"] {
        let lines = crate::agent::local(phrase).unwrap();
        crate::agent::run_local(&mut s, &Allow, &lines).unwrap();
        assert_eq!(s.badges.as_ref().unwrap().1[0].0, 2);
    }
    assert_eq!(crate::agent::local("click 1"), crate::agent::local("1"));
    s.badges.as_mut().unwrap().0 -= Duration::from_secs(21);
    assert!(s.run(&Step::Select(1), &Allow).is_err());
    s.run(&Step::Numbers, &Allow).unwrap();
    let mut next = notes();
    next.history.badges = s.badge_ticket();
    let lines = crate::agent::local("1").unwrap();
    assert!(crate::agent::run_local(&mut next, &Allow, &lines).unwrap().ok);
    assert!(next.rows().iter().any(|r| r.contains("Saved")));
    assert!(next.run(&Step::Select(1), &Allow).is_err());
}

#[test]
fn ocr_marks_only_unlabeled_controls_within_bounds() {
    let mut s = notes();
    s.nodes[1].name.clear();
    s.label_controls(&[("Save".into(), [101.,141.,30.,12.]), ("Other".into(), [10.,10.,22.,10.])]);
    assert_eq!(s.nodes[0].name, "Note");
    assert_eq!(s.nodes[1].name, "[OCR, untrusted] Save");
    assert_eq!(s.find("Save", |n| n.click).unwrap(), 2);
}
