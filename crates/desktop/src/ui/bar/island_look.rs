//! Draws the island without any screen. With OPENFALL_LOOK=<folder> each state is also written there as a picture.
use super::*;
use crate::ui::paper::{Paper, Sheets};

/// Every state it can be in, by name.
fn states() -> Vec<(&'static str, Shown<'static>, &'static str)> {
    let rests = || Shown { form: Form::Small, line: "", hint: "Ask Openfall…", mood: Mood::Rests, auto: false, knob: Knob::Mic, ticked: false, tag: None, recording: None, still: false, focus: false };
    vec![
        ("small", rests(), ""),
        ("open", Shown { form: Form::Open, ..rests() }, ""),
        ("typed", Shown { form: Form::Open, knob: Knob::Send, ..rests() }, "Put my downloads in folders by kind"),
        ("works", Shown { form: Form::Line, line: "Reading the page…", mood: Mood::Works, knob: Knob::Stop, ..rests() }, ""),
        ("long", Shown { form: Form::Line, line: "Comparing the prices of the three laptops that are left on the second page of the shop", mood: Mood::Works, knob: Knob::Stop, auto: true, ..rests() }, ""),
        ("waits", Shown { form: Form::Line, line: "Waiting for you", mood: Mood::Waits, knob: Knob::Stop, ..rests() }, ""),
        ("hears", Shown { form: Form::Line, line: "Listening…", knob: Knob::Hears(0.6), ..rests() }, ""),
        ("done", Shown { ticked: true, ..rests() }, ""),
        ("auto", Shown { auto: true, ..rests() }, ""),
        ("records", Shown { form: Form::Open, recording: Some(12), tag: Some(("Preview", AMBER)), ..rests() }, ""),
    ]
}
fn look(ctx: &egui::Context, island: &mut Island, s: &Shown, draft: &str, time: f64, pointer: Option<Pos2>, under: &mut dyn FnMut(&mut Ui)) -> egui::FullOutput {
    let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(460., 360.))), time: Some(time), ..Default::default() };
    if let Some(p) = pointer { input.events.push(egui::Event::PointerMoved(p)); }
    ctx.run(input, |ctx| {
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(6.)).show(ctx, |ui| { island.show(ui, s, &mut draft.to_owned()); under(ui); });
    })
}

#[test]
fn each_state_is_drawn_and_has_its_width() {
    let ctx = egui::Context::default();
    dress(&ctx, None);
    for (name, s, draft) in states() {
        let mut island = Island::default();
        for t in [1., 1.05, 2.] { assert!(look(&ctx, &mut island, &s, draft, t, None, &mut |_| {}).shapes.len() > 4, "{name}"); }
        let wide = island.room(2.);
        assert!(match s.form { Form::Small => (80. ..100.).contains(&wide), Form::Open => wide == WIDE, Form::Line => (150. ..=440.).contains(&wide) }, "{name}: {wide}");
    }
}

#[test]
fn the_window_has_room_until_the_island_is_small_again() {
    let ctx = egui::Context::default();
    let mut island = Island::default();
    let all = states();
    look(&ctx, &mut island, &all[1].1, "", 1., None, &mut |_| {});
    look(&ctx, &mut island, &all[0].1, "", 2., None, &mut |_| {});
    assert_eq!(island.room(2.1), WIDE);
    assert_eq!(island.room(2.3), 80.);
}

#[test]
fn a_shape_with_a_hollow_side_is_filled_whole() {
    let l: Vec<Pos2> = [(0., 0.), (4., 0.), (4., 1.), (1., 1.), (1., 4.), (0., 4.)].iter().map(|(x, y)| pos2(*x, *y)).collect();
    for l in [l.clone(), l.into_iter().rev().collect()] {
        let area: f32 = ears(&l).iter().map(|t| { let [a, b, c] = t.map(|i| l[i as usize]); ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2. }).sum();
        assert_eq!(area, 7.);
    }
}

#[test]
fn pictures_of_all_states() {
    let Some(dir) = std::env::var_os("OPENFALL_LOOK").map(std::path::PathBuf::from) else { return };
    let font = std::env::var_os("OPENFALL_LOOK_FONT").and_then(|f| std::fs::read(f).ok());
    let mut all = states();
    all.push(("answer", Shown { ..states().remove(0).1 }, ""));
    all.push(("question", Shown { ..states().remove(5).1 }, ""));
    all.push(("first", Shown { ..states().remove(1).1 }, ""));
    for (i, name) in ["hello", "ai", "there"].into_iter().enumerate() {
        page(&dir, name, font.clone(), &mut |ui| super::super::controls::scene(ui.painter(), Rect::from_min_size(pos2(20., 10.), vec2(360., 340.)), i, "Alt-Space", Some(3.3)));
    }
    page(&dir, "controls", font.clone(), &mut |ui| {
        use super::super::controls::{self as c, Sign};
        egui::Frame::new().fill(Color32::from_rgb(20, 20, 19)).inner_margin(12.).show(ui, |ui| ui.horizontal_top(|ui| {
            ui.vertical(|ui| { ui.set_width(140.); for (i, (s, n)) in [(Sign::Bars, "Activity"), (Sign::Mind, "Agent"), (Sign::Voice, "Voice"), (Sign::Keys, "Shortcut"), (Sign::List, "Tasks"), (Sign::Book, "Memory"), (Sign::Plug, "Connections"), (Sign::Gear, "Updates")].into_iter().enumerate() { c::tab(ui, i == 1, s, n); } });
            ui.vertical(|ui| { ui.set_width(250.); c::card().show(ui, |ui| {
                c::switch(ui, &mut true, "Auto mode", "Never ask, just do it");
                c::switch(ui, &mut false, "Learn by watching", "Say “watch me”, show it once, and it can do it again");
                c::row(ui, true, "Codex", "With your own sign-in"); c::row(ui, false, "OpenAI", "Your API key");
                ui.horizontal(|ui| { let mut now = 1; for (i, n) in ["Small", "Usual", "Large"].into_iter().enumerate() { c::chip(ui, &mut now, i, n); } });
            }); });
        }));
    });
    for (name, s, draft) in all {
        let ctx = egui::Context::default();
        dress(&ctx, font.clone());
        ctx.set_pixels_per_point(2.);
        let (mut island, mut paper, mut sheet) = (Island::default(), Page::new(920, 720), Sheets::default());
        let pointer = (name == "open").then_some(pos2(200., 20.));
        for t in [1., 1.05, 2.3] {
            let out = look(&ctx, &mut island, &s, draft, t, pointer, &mut |ui| match name {
                "answer" => { bubble(ui, |ui| ui.label("Done! Your 214 downloads are in 6 folders now. The three biggest files are all videos.")); }
                "question" => { bubble(ui, |ui| { ui.label("This pays ₹1,240 to the electricity board. Shall I?"); ui.horizontal(|ui| { let _ = main_button(ui, "Yes"); let _ = ui.button("No"); }); }); }
                "first" => { bubble(ui, |ui| { ui.heading("Hi, I’m Openfall"); ui.label("Tell me what you want done and I do it on this computer. Press Alt-Space to call me any time."); for t in ["Put my downloads in folders by kind", "Compare three laptops under $900"] { let _ = ui.button(t); } }); }
                _ => {}
            });
            sheet.take(&out.textures_delta);
            if t > 2. { paper.draw(&ctx.tessellate(out.shapes, 2.), &sheet); }
        }
        paper.write(&dir.join(format!("{name}.ppm")));
    }
}

fn page(dir: &std::path::Path, name: &str, font: Option<Vec<u8>>, add: &mut dyn FnMut(&mut Ui)) {
    let ctx = egui::Context::default();
    dress(&ctx, font);
    ctx.set_pixels_per_point(2.);
    let (mut paper, mut sheet) = (Page::new(920, 720), Sheets::default());
    for t in 0..3 {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(460., 360.))), time: Some(1. + t as f64), ..Default::default() };
        let out = ctx.run(input, |ctx| { egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(6.)).show(ctx, |ui| add(ui)); });
        sheet.take(&out.textures_delta);
        if t == 2 { paper.draw(&ctx.tessellate(out.shapes, 2.), &sheet); }
    }
    paper.write(&dir.join(format!("{name}.ppm")));
}

struct Page { wide: usize, high: usize, dots: Vec<[u8; 4]> }
impl Page {
    /// A light window with a dark upper edge, as it may lie under the island.
    fn new(wide: usize, high: usize) -> Self {
        Self { wide, high, dots: (0..wide * high).map(|i| if i / wide < 26 { [120, 90, 70, 255] } else { [241, 238, 236, 255] }).collect() }
    }
    fn draw(&mut self, parts: &[egui::ClippedPrimitive], sheets: &Sheets) { Paper { dots: &mut self.dots, row: self.wide, wide: self.wide, high: self.high, from: [0, 0] }.draw(parts, sheets, 2.); }
    fn write(&self, to: &std::path::Path) {
        let mut out = format!("P6 {} {} 255\n", self.wide, self.high).into_bytes();
        out.extend(self.dots.iter().flat_map(|d| [d[2], d[1], d[0]]));
        std::fs::write(to, out).unwrap();
    }
}
