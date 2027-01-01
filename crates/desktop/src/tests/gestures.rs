use super::*;

#[test]
fn drag_checks_both_rows_and_verifies_the_change() {
    let st = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&st);
    let drag = Step::Gesture { kind: Gesture::Drag, id: 1, to: Some(2) };
    let deny = Ask::new(false);
    assert!(s.run(&drag, &deny).unwrap_err().contains("Denied"));
    assert!(deny.1.borrow()[0].contains("Trash"));
    assert!(s.run(&Step::Gesture { kind: Gesture::RightClick, id: 2, to: None }, &deny).unwrap_err().contains("Denied"));
    assert!(st.borrow().gestures.is_empty());
    assert_eq!(s.run(&drag, &Allow).unwrap()["verified"], true);
    assert_eq!(st.borrow().gestures, [(Gesture::Drag, (120., 70.), Some((270., 100.)))]);
}

#[test]
fn pixel_drag_checks_and_maps_both_points() {
    let st = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&st);
    s.run(&Step::Look, &Allow).unwrap();
    let drag = Step::from_json(&json!({"op":"drag_at","x":20,"y":20,"to_x":380,"to_y":60,"label":"Item"})).unwrap();
    let deny = Ask::new(false);
    assert!(s.run(&drag, &deny).unwrap_err().contains("Denied"));
    assert!(deny.1.borrow()[0].contains("Delete saved game"));
    assert!(st.borrow().gestures.is_empty());
    assert_eq!(s.run(&drag, &Allow).unwrap()["verified"], true);
    assert_eq!(st.borrow().gestures, [(Gesture::Drag, (110.25, 60.25), Some((290.25, 80.25)))]);
}

#[test]
fn unchanged_gesture_is_not_repeated() {
    let st = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&st);
    let step = Step::Gesture { kind: Gesture::Hover, id: 1, to: None };
    assert_eq!(s.run(&step, &Allow).unwrap()["verified"], false);
    assert!(s.run(&step, &Allow).unwrap_err().contains("Skipped"));
    assert_eq!(st.borrow().gestures.len(), 1);
}

#[test]
fn failed_drag_releases_before_restoring() {
    use crate::platform::{pointer, Mouse};
    let events = RefCell::new(vec![]);
    let result = pointer(Gesture::Drag, (0., 0.), Some((20., 20.)), &Allow, |_| Ok(()), |event, _, _| {
        events.borrow_mut().push(event);
        if event == Mouse::Drag { Err("interrupted".into()) } else { Ok(()) }
    }, || {
        assert_eq!(*events.borrow(), [Mouse::Move, Mouse::Down, Mouse::Drag, Mouse::Up]);
        Ok(())
    });
    assert_eq!(result.unwrap_err(), "interrupted");
}

#[test]
fn stop_while_held_releases_and_restores() {
    use crate::platform::{pointer, Mouse};
    use std::cell::Cell;
    struct Stop(Cell<bool>);
    impl Gate for Stop {
        fn check(&self) -> Result<()> {
            if self.0.get() { Err("Stopped".into()) } else { Ok(()) }
        }
        fn ask(&self, _: &str, _: &str) -> Result<()> { unreachable!() }
    }
    let gate = Stop(Cell::new(false));
    let events = RefCell::new(vec![]);
    let restored = Cell::new(false);
    let result = pointer(Gesture::RightClick, (1., 2.), None, &gate, |_| Ok(()), |event, _, _| {
        events.borrow_mut().push(event);
        if event == Mouse::Down {
            gate.0.set(true);
        }
        Ok(())
    }, || {
        restored.set(true);
        Ok(())
    });
    assert_eq!(result.unwrap_err(), "Stopped");
    assert_eq!(*events.borrow(), [Mouse::Move, Mouse::Down, Mouse::Up]);
    assert!(restored.get());
}

#[test]
fn pixel_gesture_does_not_retry_on_no_effect() {
    let st = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&st);
    s.run(&Step::Look, &Allow).unwrap();
    let hover = Step::GestureAt { kind: Gesture::Hover, at: (20, 20), to: None, label: "Item".into() };
    assert_eq!(s.run(&hover, &Allow).unwrap()["verified"], false);
    assert!(s.run(&hover, &Allow).unwrap_err().contains("Skipped"));
    assert!(st.borrow().clicks.is_empty());
    assert_eq!(st.borrow().gestures.len(), 1);
}

#[test]
fn held_inputs_unwind_on_exit_error_and_drop() {
    let state = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&state);
    let key = Step::Hold { down:true, key:Some("shift".into()), id:None };
    assert!(s.run(&key,&Ask::new(false)).is_err());
    assert!(state.borrow().held.is_empty());
    crate::agent::run_local(&mut s,&Allow,&["hold key shift".into(),"hold mouse #1".into()]).unwrap();
    assert_eq!(state.borrow().held, ["shift true","mouse true","mouse false","shift false"]);
    s.run(&key,&Allow).unwrap();
    assert!(s.run(&Step::Zoom(999),&Allow).is_err());
    assert_eq!(state.borrow().held.last().unwrap(),"shift false");
    s.run(&key,&Allow).unwrap();
    drop(s);
    assert_eq!(state.borrow().held.last().unwrap(),"shift false");
}

#[test]
fn stop_releases_held_input_even_when_gate_is_closed() {
    struct Stop;
    impl Gate for Stop {
        fn check(&self) -> Result<()> { Err("Cancelled".into()) }
        fn ask(&self, _: &str, _: &str) -> Result<()> { unreachable!() }
    }
    let state = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&state);
    s.run(&Step::Hold { down:true, key:None, id:Some(1) }, &Allow).unwrap();
    assert!(s.run(&Step::Look, &Stop).is_err());
    assert_eq!(state.borrow().held, ["mouse true", "mouse false"]);
}

#[test]
fn mcp_hold_release_and_point() {
    let state = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&state);
    let args = json!({"steps":[{"op":"hold","key":"shift"},{"op":"point","id":1,"text":"target"},
        {"op":"release","key":"shift"},{"op":"zoom","id":1}]});
    let result = crate::mcp::call(&mut s, "act", &args, &Allow).unwrap();
    assert_eq!(result["all_verified"], true);
    assert!(result["image_jpeg"].is_string());
    assert_eq!(state.borrow().held, ["shift true", "shift false"]);
}

#[test]
fn replacement_instance_refuses_mutation_and_releases_input() {
    let state = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&state);
    s.run(&Step::Hold { down:true, key:Some("shift".into()), id:None }, &Allow).unwrap();
    s.instance = Some(crate::platform::Identity::default());
    let error = s.run(&Step::Click { id:1, expect:None }, &Allow).unwrap_err();
    assert!(error.contains("app changed"));
    assert_eq!(state.borrow().held, ["shift true", "shift false"]);
}

#[test]
fn named_gestures_use_the_local_route() {
    let st = Rc::new(RefCell::new(CanvasState::default()));
    let mut s = canvas(&st);
    for (request, kind) in [("double-click Close", Gesture::DoubleClick), ("right click on the Close button", Gesture::RightClick)] {
        let lines = crate::agent::sure(&mut s, &Allow, request).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].step(&|_, _| unreachable!()).unwrap(), Step::Gesture { id: 1, kind, to: None });
    }
    for request in ["right click 2", "double click Close and wait", "right click Missing"] {
        assert!(crate::agent::sure(&mut s, &Allow, request).is_err());
    }
    assert!(st.borrow().gestures.is_empty());
}
