//! Eyes and hands for what moves by itself, on a phone: one finger on the glass, and pictures of the one
//! app in front. The app itself makes sure that this is still in front and that nobody else touches it.
use super::*;
use crate::{capture::shot::Rgb, engine::session::Hands, platform::{Mouse, Point}};
use std::{io::{BufReader, Read}, time::{Duration, Instant}};

/// Android gives three single pictures a second at most.
const PICTURE: u64 = 450;
/// Of the whole screen, once the person has allowed it, they come as fast as they are drawn.
const STREAM: u64 = 15;
const FIRST: u64 = 3000;

pub(super) struct Quick<S> {
    io: BufReader<S>,
    place: [f64; 4],
    last: Option<(u64, Rgb)>,
    /// The finger is on the glass.
    down: bool,
    streams: bool,
    fresh: bool,
    checked: Option<Instant>,
}

fn told(e: String) -> String {
    match e.as_str() {
        STALE => "The window moved, or is not in front any more".into(),
        _ => e,
    }
}

impl<S: Read + Write> Quick<S> {
    pub fn new(mut io: BufReader<S>, package: &str, window: i32) -> Result<Self> {
        let v = exchange(&mut io, json!({"op":"begin","package":package,"window":window})).map_err(told)?;
        let place: [f64; 4] = serde_json::from_value(v["place"].clone()).map_err(|_| BLOCK)?;
        if place[2] < 80. || place[3] < 80. { return Err("The window is not on screen".into()); }
        let mut q = Self { io, place, last: None, down: false, streams: v["streams"] == true, fresh: false, checked: None };
        // Better known now than after a while of playing blind.
        q.look(FIRST)?;
        Ok(q)
    }
    fn ask(&mut self, q: Value) -> Result<Value> { exchange(&mut self.io, q).map_err(told) }
    /// The newest picture; the last one again when nothing new came within `wait` milliseconds.
    fn look(&mut self, wait: u64) -> Result<()> {
        let after = self.last.as_ref().map_or(0, |l| l.0);
        let v = self.ask(json!({"op":"frame","after":after,"wait":wait}))?;
        self.fresh = v["fresh"] == true;
        if v["same"] == true { return if self.last.is_some() { Ok(()) } else { Err("The window cannot be seen".into()) }; }
        let size = |k: &str| v[k].as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| (2..=2048).contains(n)).ok_or(LOST);
        let (n, w, h) = (v["n"].as_u64().ok_or(LOST)?, size("w")?, size("h")?);
        let mut data = vec![0; w * h * 4];
        self.io.read_exact(&mut data).map_err(|_| LOST)?;
        self.streams = v["streams"] == true;
        let mut px = vec![0; w * h * 3];
        for (to, from) in px.chunks_exact_mut(3).zip(data.chunks_exact(4)) { to.copy_from_slice(&from[..3]); }
        self.last = Some((n, Rgb { w, h, px }));
        Ok(())
    }
}

impl<S: Read + Write + Send> Hands for Quick<S> {
    fn place(&self) -> [f64; 4] { self.place }
    fn touch(&self) -> bool { true }
    fn fresh(&self) -> bool { self.fresh }
    fn closely(&mut self) -> Result<()> {
        self.streams = self.ask(json!({"op":"stream"}))? == true;
        Ok(())
    }
    fn frame(&mut self, most: usize) -> Result<Rgb> {
        // With the finger down nothing may wait: it has to be lifted on time.
        self.look(if self.down { 0 } else if self.streams { STREAM } else { PICTURE })?;
        let img = &self.last.as_ref().ok_or("The window cannot be seen")?.1;
        Ok(img.smaller(most))
    }
    fn key(&mut self, key: &str, down: bool) -> Result<()> {
        if !down { return Ok(()); }
        if key != "enter" { return Err(format!("a phone has no key {key:?}")); }
        self.ask(json!({"op":"enter"})).map(drop)
    }
    fn letter(&mut self, c: char) -> Result<()> { self.ask(json!({"op":"letter","text":c.to_string()})).map(drop) }
    fn mouse(&mut self, what: Mouse, right: bool, (x, y): Point) -> Result<()> {
        // Nothing floats above the glass.
        if what == Mouse::Move || !self.down && matches!(what, Mouse::Drag | Mouse::Up) { return Ok(()); }
        if right { return Err("a finger has no right button".into()); }
        let op = match what { Mouse::Down => "down", Mouse::Up => "up", _ => "drag" };
        // Whatever comes of it, it does not stay down.
        if what == Mouse::Up { self.down = false; }
        let v = self.ask(json!({"op":op,"x":x.round(),"y":y.round()}))?;
        if v["covered"] == true { return Err(format!("the click at {x:.0},{y:.0} was left out: something else lies there")); }
        self.down = what != Mouse::Up;
        self.fresh &= what == Mouse::Drag;
        Ok(())
    }
    fn turn(&mut self, _: i32, _: i32) -> Result<()> { Err("a phone has no mouse that turns the view: drag instead".into()) }
    fn wheel(&mut self, lines: i32) -> Result<()> { self.ask(json!({"op":"wheel","lines":lines.clamp(-20, 20)})).map(drop) }
    fn free(&mut self) -> Result<()> {
        if crate::ui::show::stopped() { return Err("Stopped".into()); }
        if self.checked.is_some_and(|c| c.elapsed() < Duration::from_millis(60)) { return Ok(()); }
        self.checked = Some(Instant::now());
        self.ask(json!({"op":"free"})).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Answers that lie ready, and what was asked for.
    struct Phone { says: Cursor<Vec<u8>>, asked: std::sync::Arc<std::sync::Mutex<Vec<u8>>> }
    impl Read for Phone { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { self.says.read(b) } }
    impl Write for Phone {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.asked.lock().unwrap().extend(b); Ok(b.len()) }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }
    fn phone(says: &[&[u8]]) -> (Result<Quick<Phone>>, std::sync::Arc<std::sync::Mutex<Vec<u8>>>) {
        let asked = std::sync::Arc::default();
        (Quick::new(BufReader::new(Phone { says: Cursor::new(says.concat()), asked: std::sync::Arc::clone(&asked) }), "org.game", 7), asked)
    }
    const BEGUN: &[u8] = b"{\"ok\":true,\"data\":{\"place\":[0,100,1000,2000]}}\n";
    const FRAME: &[u8] = b"{\"ok\":true,\"data\":{\"n\":4,\"w\":2,\"h\":2}}\n\x01\x02\x03\xff\n\x05\x06\xff\x07\x08\x09\xff\x0a\x0b\x0c\xff";

    #[test]
    fn pictures_and_one_finger() {
        let (q, asked) = phone(&[BEGUN, FRAME, b"{\"ok\":true,\"data\":{\"same\":true}}\n", b"{\"ok\":true,\"data\":{}}\n", b"{\"ok\":true,\"data\":{\"same\":true}}\n", b"{\"ok\":true,\"data\":{}}\n", b"{\"ok\":true,\"data\":{\"covered\":true}}\n"]);
        let mut q = q.unwrap();
        assert_eq!((q.place(), q.touch()), ([0., 100., 1000., 2000.], true));
        // A new line inside of a picture is no end of it.
        assert_eq!(q.frame(960).unwrap().px, [1, 2, 3, 10, 5, 6, 7, 8, 9, 10, 11, 12]);
        q.mouse(Mouse::Move, false, (5., 5.)).unwrap();
        q.mouse(Mouse::Down, false, (300., 400.)).unwrap();
        q.frame(960).unwrap();
        q.mouse(Mouse::Up, false, (300., 400.)).unwrap();
        assert!(q.mouse(Mouse::Down, false, (9., 9.)).unwrap_err().starts_with("the click"));
        assert!(q.mouse(Mouse::Down, true, (9., 9.)).is_err() && q.turn(1, 1).is_err());
        let asked: Vec<Value> = String::from_utf8(asked.lock().unwrap().clone()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(asked.iter().map(|q| q["op"].as_str().unwrap()).collect::<Vec<_>>(), ["begin", "frame", "frame", "down", "frame", "up", "down"]);
        assert_eq!(asked.iter().filter(|q| q["op"] == "frame").map(|q| (q["after"].as_u64().unwrap(), q["wait"].as_u64().unwrap())).collect::<Vec<_>>(), [(0, FIRST), (4, PICTURE), (4, 0)]);
    }
    #[test]
    fn what_ends_it_is_said() {
        assert_eq!(phone(&[b"{\"error\":\"protected\"}\n"]).0.err().unwrap(), BLOCK);
        assert!(phone(&[BEGUN, b"{\"error\":\"stale\"}\n"]).0.err().unwrap().contains("not in front"));
        assert!(phone(&[BEGUN, b"{\"error\":\"taken\"}\n"]).0.err().unwrap().contains("took over"));
        assert_eq!(phone(&[BEGUN, b"{\"ok\":true,\"data\":{\"n\":1,\"w\":9999,\"h\":2}}\n"]).0.err().unwrap(), LOST);
        assert_eq!(phone(&[BEGUN, &FRAME[..50]]).0.err().unwrap(), LOST);
    }
}
