//! Draws the island without any screen. With OPENFALL_LOOK=<folder> each state is also written there as a picture.
use super::*;
use super::super::{demo::{self, Scene}, letters::dress};
use crate::ui::paper::{Paper, Sheets, Tiles};

/// Every state it can be in, by name.
fn states() -> Vec<(&'static str, Shown<'static>, &'static str)> {
    let rests = || Shown { form: Form::Small, jobs: &[], watching: false, line: "", hint: "Ask Openfall…", mood: Mood::Rests, auto: false, knob: Knob::Mic, ticked: false, tag: None, recording: None, still: false, focus: false };
    vec![
        ("small", rests(), ""),
        ("open", Shown { form: Form::Open, ..rests() }, ""),
        ("typed", Shown { form: Form::Open, knob: Knob::Send, ..rests() }, "Put my downloads in folders by kind"),
        ("works", Shown { form: Form::Line, line: "Reading the page…", mood: Mood::Works, knob: Knob::Stop, ..rests() }, ""),
        ("long", Shown { form: Form::Line, line: "Comparing the prices of the three laptops that are left on the second page of the shop", mood: Mood::Works, knob: Knob::Stop, auto: true, ..rests() }, ""),
        ("waits", Shown { form: Form::Line, line: "Yes or no?", mood: Mood::Waits, knob: Knob::Stop, ..rests() }, ""),
        ("hears", Shown { knob: Knob::Hears(0.6), ..rests() }, ""),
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
        assert!(match s.form { Form::Small => (80. ..100.).contains(&wide), Form::Open => wide == WIDE + if s.recording.is_some() { 55. } else { 0. }, Form::Line => (150. ..=440.).contains(&wide) }, "{name}: {wide}");
    }
}

#[test]
fn the_window_has_room_until_the_island_is_small_again() {
    let ctx = egui::Context::default();
    dress(&ctx, None);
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
    let mut all = states();
    all.push(("answer", Shown { ..states().remove(0).1 }, ""));
    all.push(("first", Shown { ..states().remove(1).1 }, ""));
    for dim in [false, true] {
        let brain = |name: &str| Scene::Brain { name: name.into(), near: false };
        for (name, scene, t) in [("job-types", Scene::Job, 2.6), ("job-works", Scene::Job, 4.75), ("job", Scene::Job, 7.4), ("brain", brain("Codex"), 1.), ("keys", Scene::Keys("Alt-Space".into()), 0.3), ("keys3", Scene::Keys("Shift-Alt-Space".into()), 1.2)] {
            page(&dir, &format!("demo-{name}{}", if dim { "-dark" } else { "" }), dim, demo::SIZE, &mut |ui| demo::draw(ui.painter(), Rect::from_min_size(pos2(0., 0.), demo::SIZE), &scene, dim, Some(t)));
        }
    }
    for dim in [false, true] { page(&dir, if dim { "controls-dark" } else { "controls" }, dim, vec2(560., 420.), &mut |ui| {
        use super::super::{controls as c, letters::Sign};
        ui.painter().rect_filled(ui.max_rect(), 0., ui.visuals().panel_fill);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| { ui.set_width(170.); for (i, (s, n)) in [(Sign::Bars, "Activity"), (Sign::Person, "Agent"), (Sign::Wave, "Voice"), (Sign::Keys, "Shortcut and look"), (Sign::List, "Tasks"), (Sign::Mind, "Memory"), (Sign::Puzzle, "Connections"), (Sign::Shield, "Updates and bar")].into_iter().enumerate() { c::tab(ui, i == 1, s, n); } });
            ui.vertical(|ui| { ui.set_width(340.); c::card(ui).show(ui, |ui| {
                c::switch(ui, &mut true, "Auto mode", "Never ask, just do it");
                c::switch(ui, &mut false, "Learn by watching", "Say “watch me”, show it once, and it can do it again");
                c::choice(ui, Some(Sign::Terminal), true, "Codex", "With your own sign-in", true); c::choice(ui, Some(Sign::Key), false, "OpenAI", "Your API key", false);
                c::trial(ui, Sign::Moon, "Explain how an eclipse works");
                
                ui.horizontal(|ui| { for end in ["done", "not done", "stopped"] { let (r, _) = ui.allocate_exact_size(vec2(18., 18.), Sense::hover()); c::ended(ui.painter(), r.center(), dim, end); } });
            }); });
        });
    }); }
    for (name, s, draft) in all {
        let ctx = egui::Context::default();
        dress(&ctx, None);
        ctx.set_pixels_per_point(2.);
        let (mut island, mut paper, mut sheet) = (Island::default(), Page::new(920, 720), Sheets::default());
        let pointer = (name == "open").then_some(pos2(200., 20.));
        for t in [1., 1.05, 2.3] {
            let out = look(&ctx, &mut island, &s, draft, t, pointer, &mut |ui| match name {
                "answer" => { note(ui, "Add an AI first. Click the bird."); }
                "first" => { bubble(ui, |ui| { ui.heading("Hi, I’m Openfall"); ui.label("Tell me what you want done and I do it on this computer. Press Alt-Space to call me any time."); for t in ["Put my downloads in folders by kind", "Compare three laptops under $900"] { let _ = ui.button(t); } }); }
                _ => {}
            });
            sheet.take(&out.textures_delta);
            if t > 2. { paper.draw(&ctx.tessellate(out.shapes, 2.), &sheet); }
        }
        paper.write(&dir.join(format!("{name}.ppm")));
    }
}

/// The page of the shortcut and the one of the tasks, line by line as in the pictures of the Mac's window.
#[test]
fn pictures_of_settings() {
    use super::super::controls as c;
    let Some(dir) = std::env::var_os("OPENFALL_LOOK").map(std::path::PathBuf::from) else { return };
    let part = |ui: &mut Ui, name: &str, add: &mut dyn FnMut(&mut Ui)| {
        ui.spacing_mut().item_spacing.y = 0.;
        if ui.min_rect().height() > 1. { ui.add_space(if name.is_empty() { 10. } else { 30. }); }
        if !name.is_empty() { c::heading(ui, name); }
        c::card(ui).show(ui, |ui| { ui.set_width(ui.available_width()); ui.push_id(name, |ui| c::rows(ui, |ui| add(ui))); });
    };
    for dim in [false, true] { for tasks in [false, true] {
        page(&dir, &format!("settings-{}{}", if tasks { "tasks" } else { "look" }, if dim { "-dark" } else { "" }), dim, vec2(600., 760.), &mut |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0., ui.visuals().panel_fill);
            let inside = ui.max_rect().shrink2(vec2(20., 20.));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inside), |ui| if tasks {
                part(ui, "", &mut |ui| {
                    c::switch(ui, &mut false, "Auto mode", "Asks nothing, not even before it orders, pays or deletes what you asked for");
                    c::line(ui, "On a request, Openfall", "", |ui| c::picker(ui, &mut 0, &[(0, "Does it".into())]));
                });
                part(ui, "Later", &mut |ui| { c::switch(ui, &mut false, "Automatic tasks", "At a time, or when a file or message comes in. Try “every Monday at 9, open my report”."); });
                part(ui, "Shown once, done again", &mut |ui| { c::switch(ui, &mut true, "Learn by watching", "Say “watch me”, do it once, then ask for it by name"); });
                part(ui, "Saved workflows", &mut |ui| {
                    c::line(ui, "weekly report", "Asks for week", |ui| { let _ = ui.button("Forget…"); let _ = ui.button("Run…"); });
                    c::line(ui, "Another one", "", |ui| { let _ = ui.button("Save…"); });
                });
            } else {
                part(ui, "Shortcut", &mut |ui| {
                    c::line(ui, "Open Openfall with", "", |ui| c::picker(ui, &mut 0, &[(0, "Option-Space".into())]));
                    c::trouble(ui, "Option-Space is taken by macOS or another app. Try Control-Space.");
                    c::switch(ui, &mut true, "Works after quitting", "The shortcut starts Openfall again");
                    c::switch(ui, &mut false, "Open at login", "Starts out of sight, so the shortcut works right away");
                });
                part(ui, "Cursor and drawings", &mut |ui| {
                    use crate::ui::look::Color;
                    c::line(ui, "Colour", "", |ui| c::colours(ui, &mut Color::Usual, &Color::ALL.map(|c| (c, c.label(), if c == Color::Usual { [64, 140, 255] } else { c.rgb() }))));
                    for (name, all) in [("Words on screen", ["Small", "Usual", "Large"]), ("Cursor speed", ["Calm", "Usual", "Fast"])] {
                        c::line(ui, name, "", |ui| c::segments(ui, &mut 1, &[(0, all[0]), (1, all[1]), (2, all[2])]));
                    }
                });
            });
        });
    } }
}

/// The same replies and questions as in the pictures of the Mac's bar, to lay them side by side.
#[test]
fn pictures_of_replies_and_questions() {
    use super::super::{letters::drawable, reply::{Reply, Words, SHADE}};
    let Some(dir) = std::env::var_os("OPENFALL_LOOK").map(std::path::PathBuf::from) else { return };
    let said = |text: &str, about: &str, asked: bool| Words { text: text.into(), about: about.into(), asked, ..Default::default() };
    let replies = [Words { from: "open-meteo.com".into(), ..said("28°C and clear in Lisbon, 31° at most today ☀️", "", false) }, said("Your blue pen is in the cart 🛒 It costs ₹45 and comes tomorrow.", "", false),
        said("Found two people called Priya 🙂 Which one do you mean, Priya Sharma or Priya from work?", "", true)];
    let questions = [said("Place this order for ₹699?", "", true), said("Send this to Anna?", "“I will be ten minutes late, please start without me. The slides are in the shared folder.”", true),
        said("This command can destroy something. Run it?", "rm -rf build/output", true)];
    for (name, all) in [("bubbles", replies), ("questions", questions)] { for dim in [false, true] {
        page(&dir, &format!("{name}{}", if dim { "-dark" } else { "" }), dim, vec2(420., 430.), &mut |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0., if dim { Color32::from_gray(36) } else { Color32::from_rgb(236, 238, 241) });
            let mut top = 8.;
            for words in &all {
                let mut r = Reply::default();
                let words = Words { text: drawable(ui.ctx(), &words.text), about: drawable(ui.ctx(), &words.about), ..words.clone() };
                r.tell(ui.ctx(), Some(words), None, false, 0.);
                let place = Rect::from_min_size(pos2((420. - r.size.x) / 2. - SHADE, top), r.size + Vec2::splat(2. * SHADE));
                top += place.height() - 8.;
                ui.scope_builder(egui::UiBuilder::new().max_rect(place).id_salt(top as i32), |ui| { r.draw(ui, true, 5., &mut |_| false, &mut |_| {}); });
            }
        });
    } }
}

fn page(dir: &std::path::Path, name: &str, dim: bool, size: Vec2, add: &mut dyn FnMut(&mut Ui)) {
    let ctx = egui::Context::default();
    dress(&ctx, None);
    ctx.set_theme(if dim { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.set_pixels_per_point(2.);
    let (mut paper, mut sheet) = (Page::new(size.x as usize * 2, size.y as usize * 2), Sheets::default());
    for t in 0..3 {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(1. + t as f64), ..Default::default() };
        let out = ctx.run(input, |ctx| { egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| add(ui)); });
        sheet.take(&out.textures_delta);
        if t == 2 {
            let began = std::time::Instant::now();
            paper.draw(&ctx.tessellate(out.shapes, 2.), &sheet);
            println!("{name}: painted in {:.1} ms", began.elapsed().as_secs_f64() * 1e3);
        }
    }
    paper.write(&dir.join(format!("{name}.ppm")));
}

/// How long one picture of the welcome takes while it moves, on dots as fine as those of a good laptop.
#[test]
fn the_moving_pictures_are_painted_in_time() {
    let ctx = egui::Context::default();
    dress(&ctx, None);
    ctx.set_pixels_per_point(1.5);
    let (mut dots, mut tiles, mut sheet, mut took) = (vec![[0; 4]; 642 * 804], Tiles::default(), Sheets::default(), vec![]);
    for i in 0..300 {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, demo::SIZE)), time: Some(i as f64 / 30.), ..Default::default() };
        let began = std::time::Instant::now();
        let out = ctx.run(input, |ctx| { egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| demo::draw(ui.painter(), ui.max_rect(), &Scene::Job, false, Some(i as f64 / 30.))); });
        sheet.take(&out.textures_delta);
        let parts = ctx.tessellate(out.shapes, 1.5);
        let count = tiles.paint(Paper { dots: &mut dots, row: 642, wide: 642, high: 804, from: [0, 0] }, [255; 4], &parts, &sheet, 1.5);
        took.push((began.elapsed().as_secs_f64() * 1e3, count));
    }
    let mut times: Vec<f64> = took.iter().map(|t| t.0).collect();
    times.sort_by(f64::total_cmp);
    println!("usual {:.1} ms, nine of ten under {:.1} ms, longest {:.1} ms; squares: {:?}", times[150], times[270], times[299], took.iter().step_by(30).map(|t| t.1).collect::<Vec<_>>());
    assert!(times[150] < 60., "far too slow: {:.1} ms", times[150]);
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

#[test]
fn typing_during_the_flight_keeps_the_words_and_waits_to_open() {
    let ctx = egui::Context::default();
    dress(&ctx, None);
    let mut island = Island::default();
    let mut draft = String::new();
    let mut shown = states().into_iter().find(|(_, s, _)| s.form == Form::Open).unwrap().1;
    for i in 0..3 {
        shown.focus = i == 0;
        island.waiting = i < 2;
        let mut input = egui::RawInput { time: Some(i as f64), ..Default::default() };
        if i == 1 { input.events.push(egui::Event::Text("Hello".into())); }
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| { island.show(ui, &shown, &mut draft); });
        });
        if i < 2 { assert!(island.born.is_none()); }
    }
    assert_eq!(draft, "Hello");
    assert_eq!(island.born, Some(2.));
    assert_eq!(island.now(2.), HIGH);
}


#[test]
fn hover_reverses_without_a_flash_and_failure_settles() {
    let ctx = egui::Context::default();
    dress(&ctx, None);
    let mut island = Island::default();
    let idle = &states()[0].1;
    for t in [1., 2.] { look(&ctx, &mut island, idle, "", t, None, &mut |_| {}); }
    let near = Some(pos2(230., 24.));
    look(&ctx, &mut island, idle, "", 3., near, &mut |_| {});
    look(&ctx, &mut island, idle, "", 3.06, Some(pos2(20., 20.)), &mut |_| {});
    assert!((island.hover(3.06) - 0.5).abs() < 0.01);
    assert_eq!(island.hover(3.2), 0.);
    island.flash(EMBER, 4.);
    for t in [4.1, 4.3, 4.9, 5., 6.] { look(&ctx, &mut island, idle, "", t, None, &mut |_| {}); }
    assert!(island.flash.is_none());
    let out = look(&ctx, &mut island, idle, "", 7., None, &mut |_| {});
    assert!(out.viewport_output[&egui::ViewportId::ROOT].repaint_delay > std::time::Duration::from_secs(1));
}

#[test]
fn the_menu_takes_its_final_height_from_the_start() {
    let ctx = egui::Context::default();
    dress(&ctx, None);
    let mut island = Island::default();
    let mut heights = Vec::new();
    for t in [1., 1.04, 1.1, 2.] {
        look(&ctx, &mut island, &states()[0].1, "", t, None, &mut |ui| {
            bubble(ui, |ui| ui.label("Settings and activity…"));
            heights.push(ui.min_rect().height());
        });
    }
    assert!(heights.iter().all(|h| (*h - heights[0]).abs() < 0.01), "{heights:?}");
}
