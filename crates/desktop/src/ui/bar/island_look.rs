//! Draws the island without any screen. With OPENFALL_LOOK=<folder> each state is also written there as a picture.
use super::*;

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
        let (mut island, mut paper, mut sheet) = (Island::default(), Paper::new(920, 720), Sheet::default());
        let pointer = (name == "open").then_some(pos2(200., 20.));
        for t in [1., 1.05, 2.3] {
            let out = look(&ctx, &mut island, &s, draft, t, pointer, &mut |ui| match name {
                "answer" => { bubble(ui, |ui| ui.label("Done! Your 214 downloads are in 6 folders now. The three biggest files are all videos.")); }
                "question" => { bubble(ui, |ui| { ui.label("This pays ₹1,240 to the electricity board. Shall I?"); ui.horizontal(|ui| { let _ = main_button(ui, "Yes"); let _ = ui.button("No"); }); }); }
                "first" => { bubble(ui, |ui| { ui.heading("Hi, I’m Openfall"); ui.label("Tell me what you want done and I do it on this computer. Press Alt-Space to call me any time."); for t in ["Put my downloads in folders by kind", "Compare three laptops under $900"] { let _ = ui.button(t); } }); }
                _ => {}
            });
            sheet.take(&out.textures_delta);
            if t > 2. { for part in ctx.tessellate(out.shapes, 2.) { paper.draw(&part, &sheet, 2.); } }
        }
        paper.write(&dir.join(format!("{name}.ppm")));
    }
}

fn page(dir: &std::path::Path, name: &str, font: Option<Vec<u8>>, add: &mut dyn FnMut(&mut Ui)) {
    let ctx = egui::Context::default();
    dress(&ctx, font);
    ctx.set_pixels_per_point(2.);
    let (mut paper, mut sheet) = (Paper::new(920, 720), Sheet::default());
    for t in 0..3 {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(460., 360.))), time: Some(1. + t as f64), ..Default::default() };
        let out = ctx.run(input, |ctx| { egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(6.)).show(ctx, |ui| add(ui)); });
        sheet.take(&out.textures_delta);
        if t == 2 { for part in ctx.tessellate(out.shapes, 2.) { paper.draw(&part, &sheet, 2.); } }
    }
    paper.write(&dir.join(format!("{name}.ppm")));
}

/// The letters, as egui hands them out.
#[derive(Default)]
struct Sheet { wide: usize, high: usize, ink: Vec<f32> }
impl Sheet {
    fn take(&mut self, delta: &egui::TexturesDelta) {
        for (_, d) in &delta.set {
            let egui::ImageData::Font(f) = &d.image else { continue };
            let [w, h] = f.size;
            if d.pos.is_none() { (self.wide, self.high, self.ink) = (w, h, vec![0.; w * h]); }
            let [x0, y0] = d.pos.unwrap_or_default();
            for y in 0..h { for x in 0..w { self.ink[(y + y0) * self.wide + x + x0] = f.pixels[y * w + x]; } }
        }
    }
    fn at(&self, u: f32, v: f32) -> f32 {
        let (x, y) = ((u * self.wide as f32 - 0.5).max(0.), (v * self.high as f32 - 0.5).max(0.));
        let get = |x: usize, y: usize| self.ink.get(y.min(self.high - 1) * self.wide + x.min(self.wide - 1)).copied().unwrap_or(0.);
        let (i, j, a, b) = (x as usize, y as usize, x.fract(), y.fract());
        (get(i, j) * (1. - a) + get(i + 1, j) * a) * (1. - b) + (get(i, j + 1) * (1. - a) + get(i + 1, j + 1) * a) * b
    }
}
struct Paper { wide: usize, high: usize, dots: Vec<[f32; 3]> }
impl Paper {
    /// A light window with a dark lower half, as it may lie under the island.
    fn new(wide: usize, high: usize) -> Self {
        Self { wide, high, dots: (0..wide * high).map(|i| if i / wide < 26 { [70., 90., 120.] } else { [236., 238., 241.] }).collect() }
    }
    fn draw(&mut self, part: &egui::ClippedPrimitive, sheet: &Sheet, k: f32) {
        let egui::epaint::Primitive::Mesh(m) = &part.primitive else { return };
        let clip = part.clip_rect * k;
        for t in m.indices.chunks(3) {
            let v = [0, 1, 2].map(|i| m.vertices[t[i] as usize]);
            let p = v.map(|v| pos2(v.pos.x * k, v.pos.y * k));
            let whole = (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[1].y - p[0].y) * (p[2].x - p[0].x);
            if whole.abs() < 1e-6 { continue; }
            let least = |f: fn(&Pos2) -> f32| p.iter().map(f).fold(f32::MAX, f32::min);
            let most = |f: fn(&Pos2) -> f32| p.iter().map(f).fold(f32::MIN, f32::max);
            let (x0, x1) = (least(|p| p.x).max(clip.left()).max(0.) as usize, (most(|p| p.x).min(clip.right()).max(0.).ceil() as usize).min(self.wide));
            let (y0, y1) = (least(|p| p.y).max(clip.top()).max(0.) as usize, (most(|p| p.y).min(clip.bottom()).max(0.).ceil() as usize).min(self.high));
            for y in y0..y1 { for x in x0..x1 {
                let q = pos2(x as f32 + 0.5, y as f32 + 0.5);
                let side = |a: Pos2, b: Pos2| ((b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x)) / whole;
                let w = [side(p[1], p[2]), side(p[2], p[0]), side(p[0], p[1])];
                if w.iter().any(|w| *w < 0.) { continue; }
                let mix = |f: &dyn Fn(usize) -> f32| (0..3).map(|i| w[i] * f(i)).sum::<f32>();
                let ink = sheet.at(mix(&|i| v[i].uv.x), mix(&|i| v[i].uv.y));
                let cover = mix(&|i| v[i].color.a() as f32) / 255. * ink;
                let dot = &mut self.dots[y * self.wide + x];
                for c in 0..3 { dot[c] = dot[c] * (1. - cover) + mix(&|i| v[i].color.to_array()[c] as f32) * ink; }
            } }
        }
    }
    fn write(&self, to: &std::path::Path) {
        let mut out = format!("P6 {} {} 255\n", self.wide, self.high).into_bytes();
        out.extend(self.dots.iter().flatten().map(|c| c.clamp(0., 255.) as u8));
        std::fs::write(to, out).unwrap();
    }
}
