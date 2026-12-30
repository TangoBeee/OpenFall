use super::*;
use crate::platform::Notes;
use std::{cell::RefCell, rc::Rc};

struct Allow;
impl Gate for Allow {
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn ask(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }
}
/// Records every approval request and answers with a fixed decision.
struct Ask(bool, RefCell<Vec<String>>);
impl Ask {
    fn new(allow: bool) -> Self {
        Self(allow, RefCell::new(vec![]))
    }
}
impl Gate for Ask {
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn ask(&self, title: &str, detail: &str) -> Result<()> {
        self.1.borrow_mut().push(format!("{title}\n{detail}"));
        if self.0 { Ok(()) } else { Err("Denied".into()) }
    }
}

fn notes() -> Session {
    let mut s = Session::new(Box::<Notes>::default(), true);
    s.observe(None, &Allow).unwrap();
    s
}
fn ids(s: &Session) -> Vec<String> {
    s.rows()
}

/// An app that draws its own controls with only two readable nodes.
#[derive(Default)]
struct CanvasState {
    held: Vec<String>,
    changed: bool,
    native: bool,
    lit: Vec<(usize, usize)>,
    gestures: Vec<(Gesture, Point, Option<Point>)>,
    clicks: Vec<(f64, f64, bool)>,
    ignores_background: bool,
    own_mouse: Option<bool>,
    no_own_gestures: bool,
    lent: bool,
    no_background: bool,
}
struct Canvas(Rc<RefCell<CanvasState>>);
impl Canvas {
    fn thumb(&self) -> crate::capture::shot::Thumb {
        if self.0.borrow().native {
            let value = if self.0.borrow().lit.is_empty() { 10 } else { 250 };
            return crate::capture::shot::Thumb { w:400, h:200, px:vec![value;400*200] };
        }
        let mut px = vec![10u8; 20 * 10];
        for (x, y) in &self.0.borrow().lit {
            px[y * 20 + x] = 250;
        }
        crate::capture::shot::Thumb { w: 20, h: 10, px }
    }
}
impl Desktop for Canvas {
    fn held_key(&mut self, key: &str, down: bool) -> Result<()> {
        self.0.borrow_mut().held.push(format!("{key} {down}"));
        Ok(())
    }
    fn held_mouse(&mut self, at: Option<Point>) -> Result<()> {
        self.0.borrow_mut().held.push(format!("mouse {}", at.is_some()));
        Ok(())
    }
    fn capture_rgb(&mut self) -> Result<(crate::capture::shot::Rgb, [f64; 4])> {
        self.0.borrow_mut().native = true;
        Ok((crate::capture::shot::Rgb { w:800, h:400, px:vec![10;800*400*3] }, [100.,50.,200.,100.]))
    }
    fn attach(&mut self, _: Option<&str>) -> Result<()> {
        Ok(())
    }
    fn app(&self) -> String {
        "Game".into()
    }
    fn read(&mut self) -> Result<Vec<Node>> {
        let mut n = Node::new("w", "button", "Close", "");
        n.click = true;
        if self.0.borrow().changed { n.name = "Changed".into(); }
        n.rect = Some([110., 60., 20., 20.]);
        let mut trash = Node::new("bin", "button", "Trash", "");
        trash.rect = Some([260., 90., 20., 20.]);
        if !self.0.borrow().gestures.is_empty() && !self.0.borrow().lit.is_empty() {
            n.rect = trash.rect;
        }
        Ok(vec![n, trash])
    }
    fn own_mouse(&self) -> Option<bool> {
        self.0.borrow().own_mouse
    }
    fn own_gestures(&self) -> bool {
        !self.0.borrow().no_own_gestures
    }
    fn lend(&mut self, real: bool) {
        self.0.borrow_mut().lent = real;
    }
    fn gesture(&mut self, kind: Gesture, from: Point, to: Option<Point>, _: &dyn Gate) -> Result<()> {
        let mut state = self.0.borrow_mut();
        state.gestures.push((kind, from, to));
        if state.ignores_background && !state.lent && state.own_mouse.is_some() { return Ok(()); }
        if kind == Gesture::Drag {
            state.lit.push((1, 1));
        }
        Ok(())
    }
    fn perform(&mut self, _: Option<usize>, _: &Op) -> Result<()> {
        Ok(())
    }
    fn open(&mut self, _: &str) -> Result<()> {
        Ok(())
    }
    fn capture(&mut self, full: bool) -> Result<crate::capture::shot::Shot> {
        Ok(crate::capture::shot::Shot {
            jpeg: if full { vec![1, 2, 3] } else { vec![] },
            size: if full { (400, 200) } else { (0, 0) },
            rect: [100., 50., 200., 100.],
            thumb: self.thumb(),
            ..Default::default()
        })
    }
    fn click_at(&mut self, x: f64, y: f64, borrow: bool) -> Result<()> {
        let mut st = self.0.borrow_mut();
        if !borrow && st.no_background {
            return Err(NO_BACKGROUND.into());
        }
        st.clicks.push((x, y, borrow));
        if !borrow && st.ignores_background {
            return Ok(());
        }
        // Light the thumbnail pixel under the click.
        let (tx, ty) = (((x - 100.) / 10.) as usize, ((y - 50.) / 10.) as usize);
        st.lit.push((tx, ty));
        Ok(())
    }
    fn hit(&mut self, x: f64, _: f64) -> Option<Node> {
        (x > 250.).then(|| Node::new("", "button", "Delete saved game", ""))
    }
}
fn canvas(state: &Rc<RefCell<CanvasState>>) -> Session {
    let mut s = Session::new(Box::new(Canvas(state.clone())), true);
    s.approve = Approve::Risky;
    s.observe(None, &Allow).unwrap();
    s
}

mod approve;
mod auto;
mod engine;
mod agent;
mod cart;
mod board;
mod named;
mod craft;
mod sheet;
mod store;
mod chat;
mod several;
mod later;
#[cfg(target_os = "macos")]
#[cfg(all(target_os = "macos", feature = "realtime"))]
mod stage;
mod live;
mod practice;
mod tabs;
mod pointer;
mod point;
mod gestures;
mod discipline;
mod guidance;
mod interfaces;
mod menus;
mod own_menu;
mod talk;
mod watch;
mod learn_watch;
pub(crate) mod questions;
#[cfg(target_os = "macos")]
mod commands;
mod shortcuts;
mod sight;
mod turns;

/// A scripted model: replies are streamed in small chunks. Records how many
/// steps had already run when each chunk arrived, to prove steps run mid-stream.
struct Script {
    replies: Vec<&'static str>,
    prompts: Rc<RefCell<Vec<String>>>,
}
impl crate::providers::Model for Script {
    fn label(&self) -> String {
        "script".into()
    }
    fn turn(&mut self, user: &str, _: &dyn Gate, on_text: &mut dyn FnMut(&str) -> bool) -> Result<String> {
        self.prompts.borrow_mut().push(user.to_owned());
        assert!(!self.replies.is_empty(), "asked once more than expected: {user}");
        let reply = self.replies.remove(0);
        let mut rest = reply;
        while !rest.is_empty() {
            let n = rest.char_indices().nth(7).map_or(rest.len(), |(i, _)| i);
            let (chunk, tail) = rest.split_at(n);
            rest = tail;
            if !on_text(chunk) {
                break;
            }
        }
        Ok(reply.into())
    }
}
mod workers;
mod traps;
