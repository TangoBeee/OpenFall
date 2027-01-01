//! The moving pictures of the welcome, the same as on the Mac: a job being done, where a request goes, and the keys
//! that open the island. Each has one length and repeats; who wants no movement sees how it ends.
use super::{island::{self, IVORY, LEAF, NIGHT}, letters::{bold, ink, medium, regular, Sign}};
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

pub(crate) const SIZE: Vec2 = vec2(428., 536.);
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Scene { Job, Brain { name: String, near: bool }, Keys(String) }

/// The pace of a curve with two handles, as every drawing program has it.
pub(super) fn curve([a, b, c, d]: [f32; 4], x: f32) -> f32 {
    let at = |p: f32, q: f32, t: f32| 3. * (1. - t) * (1. - t) * t * p + 3. * (1. - t) * t * t * q + t * t * t;
    let (mut low, mut high) = (0., 1.);
    for _ in 0..14 { let half = (low + high) / 2.; if at(a, c, half) < x { low = half } else { high = half } }
    at(b, d, (low + high) / 2.)
}
const EASY: [f32; 4] = [0.2, 0.8, 0.2, 1.];
const SOFT: [f32; 4] = [0.42, 0., 0.58, 1.];
const LEVEL: [f32; 4] = [1. / 3., 1. / 3., 2. / 3., 2. / 3.];
/// A value at this moment: when each change begins, how long it takes, and where it goes.
fn way(t: f32, first: f32, moves: &[(f32, f32, f32)], pace: [f32; 4]) -> f32 {
    let mut was = first;
    for &(at, takes, to) in moves {
        if t < at { break; }
        was = if t >= at + takes { to } else { was + (to - was) * curve(pace, (t - at) / takes) };
    }
    was
}
fn shows(t: f32, from: f32, to: f32, takes: f32) -> f32 { way(t, 0., &[(from, takes, 1.), (to, takes, 0.)], EASY) }

fn shadow(p: &Painter, r: Rect, radius: u8, dim: bool, small: bool) {
    let (down, blur) = if small { (2, 8) } else { (5, 28) };
    p.add(egui::epaint::Shadow { offset: [0, down], blur, spread: 0, color: Color32::from_black_alpha(if dim { 102 } else { 36 }) }.as_shape(r, radius));
}
fn text(p: &Painter, at: Pos2, side: Align2, words: &str, font: FontId, color: Color32) { p.text(at, side, words, font, color); }
fn caption(p: &Painter, all: Rect, top: f32, words: &str, dim: bool) {
    for (i, line) in words.lines().enumerate() { text(p, pos2(all.center().x, all.top() + top + 9. + 19. * i as f32), Align2::CENTER_CENTER, line, regular(14.), ink(dim, 0.72)); }
}

pub(crate) fn draw(p: &Painter, all: Rect, scene: &Scene, dim: bool, now: Option<f64>) {
    p.rect_filled(all, 14., if dim { Color32::from_rgb(46, 46, 48) } else { Color32::from_rgb(236, 238, 241) });
    let p = &p.with_clip_rect(all.intersect(p.clip_rect()));
    let (long, end) = match scene { Scene::Job => (10.5, 7.4), Scene::Brain { .. } => (2.4, 1.2), Scene::Keys(_) => (3.2, 0.2) };
    let t = now.map_or(end, |n| (n.max(0.) % long as f64) as f32);
    match scene { Scene::Job => job(p, all, dim, t, long), Scene::Brain { name, near } => brain(p, all, dim, t, name, *near), Scene::Keys(keys) => key_caps(p, all, dim, t, keys) }
}
/// Does it move just now? A picture that stands still is not drawn again.
pub(crate) fn rests(scene: &Scene, now: f64) -> bool {
    match scene { Scene::Keys(_) => { let t = now % 3.2; !(0.6..1.6).contains(&t) } Scene::Brain { near, .. } => *near, Scene::Job => (8.4..9.8).contains(&(now % 10.5)) }
}

/// Three receipts become a sheet, with their sum.
fn job(p: &Painter, all: Rect, dim: bool, t: f32, long: f32) {
    let mut p = p.clone();
    // All that moves goes together before it begins again.
    p.multiply_opacity(way(t, 0., &[(0.05, 0.2, 1.), (long - 0.55, 0.35, 0.)], EASY));
    let p = &p;
    let at = |x: f32, y: f32| pos2(all.left() + x, all.top() + y);
    let (w, dark, grey, blue) = (all.width(), Color32::from_gray(33), Color32::from_gray(115), Color32::from_rgb(51, 115, 242));
    let (bills, picks) = ([("Taxi", "$18.40"), ("Hotel", "$214.00"), ("Lunch", "$23.15")], [3.7, 4.4, 5.1]);
    let sheet = Rect::from_min_size(at(34., 294.), vec2(w - 68., 206.));
    shadow(p, sheet, 12, dim, false);
    p.rect_filled(sheet, 12., Color32::WHITE);
    for (i, c) in [(255, 69, 58), (255, 204, 0), (52, 199, 89)].into_iter().enumerate() { p.circle_filled(sheet.min + vec2(17. + 14. * i as f32, 17.), 4., Color32::from_rgb(c.0, c.1, c.2)); }
    text(p, pos2(sheet.center().x, sheet.top() + 17.), Align2::CENTER_CENTER, "Trip costs", bold(12.), dark);
    let cell = |row: usize, name: &str, sum: &str, font: FontId, color: Color32, from: Option<f32>| {
        let y = sheet.top() + 48. + 30. * row as f32;
        let seen = |late: f32| from.map_or(1., |f| way(t, 0., &[(f + late, 0.12, 1.)], EASY));
        text(p, pos2(sheet.left() + 18., y), Align2::LEFT_CENTER, name, font.clone(), color.gamma_multiply(seen(0.)));
        text(p, pos2(sheet.right() - 18., y), Align2::RIGHT_CENTER, sum, font, color.gamma_multiply(seen(0.06)));
    };
    for row in 0..5 { p.hline(sheet.x_range(), sheet.top() + 32.5 + 30. * row as f32, Stroke::new(1., Color32::from_black_alpha(20))); }
    cell(0, "Item", "Amount", medium(12.5), grey, None);
    let mut xs = vec![(0.95, 0.5, w / 2. + 160.)];
    let mut ys = vec![(0.95, 0.5, 62.)];
    for (i, (name, sum)) in bills.into_iter().enumerate() {
        let slip = Rect::from_min_size(at(34. + 124. * i as f32, 120.), vec2(112., 138.));
        shadow(p, slip, 6, dim, true);
        p.rect_filled(slip, 6., Color32::WHITE);
        let picked = shows(t, picks[i], long, 0.08);
        if picked > 0. { p.rect_stroke(slip.expand(3.), 9., Stroke::new(2., blue.gamma_multiply(picked)), StrokeKind::Inside); }
        text(p, slip.min + vec2(12., 22.), Align2::LEFT_CENTER, name, bold(12.5), dark);
        text(p, slip.min + vec2(12., 118.), Align2::LEFT_CENTER, sum, bold(12.5), dark);
        for (j, wide) in [76., 52., 64.].into_iter().enumerate() { p.rect_filled(Rect::from_min_size(slip.min + vec2(12., 46. + 14. * j as f32), vec2(wide, 4.)), 2., Color32::from_black_alpha(26)); }
        xs.push((picks[i] - 0.42, 0.36, 34. + 124. * i as f32 + 70.));
        ys.push((picks[i] - 0.42, 0.36, 204.));
        cell(i + 1, name, sum, regular(12.5), dark, Some(picks[i] + 0.1));
    }
    xs.push((5.35, 0.36, w - 128.));
    ys.push((5.35, 0.36, 466.));
    cell(4, "Total", "$255.55", bold(12.5), dark, Some(5.8));
    said(p, at(w / 2., 88.), t);
    small_island(p, at(w / 2., 44.), t);
    // Openfall's own pointer: where it goes and when, and when it presses.
    let clicks = [3.7, 4.4, 5.1, 5.75];
    for (i, from) in clicks.into_iter().enumerate() {
        let (gone, wide) = (way(t, 0., &[(from, 0.02, 0.9), (from + 0.03, 0.4, 0.)], EASY), way(t, 0.2, &[(from, 0.45, 1.)], EASY));
        if gone > 0. { p.circle_stroke(at(xs[i + 1].2, ys[i + 1].2), 21. * wide, Stroke::new(2. * wide, Color32::from_rgb(97, 115, 255).gamma_multiply(gone))); }
    }
    let size = way(t, 1., &clicks.iter().flat_map(|c| [(c - 0.06, 0.06, 0.82), (c + 0.02, 0.18, 1.)]).collect::<Vec<_>>(), EASY);
    let seen = way(t, 0., &[(0.95, 0.15, 1.)], EASY);
    if seen > 0. { pointer(p, at(way(t, w / 2. + 20., &xs, SOFT), way(t, 44., &ys, [0.6, 0., 0.3, 1.])), size, seen); }
}
fn pointer(p: &Painter, tip: Pos2, k: f32, seen: f32) {
    let body: Vec<Pos2> = [(0.1, -0.1), (0.1, 17.9), (5.3, 13.7), (13.6, 13.3)].into_iter().map(|(x, y)| tip + vec2(x, y) * k).collect();
    // Hollow at its lower side: two halves.
    for (grow, color) in [(5., Color32::from_black_alpha(20)), (3.6, Color32::WHITE)] {
        let color = color.gamma_multiply(seen);
        for half in [[0, 3, 2], [0, 2, 1]] { p.add(Shape::convex_polygon(half.map(|i| body[i]).to_vec(), color, Stroke::NONE)); }
        p.add(Shape::closed_line(body.clone(), Stroke::new(grow * k, color)));
        for q in &body { p.circle_filled(*q, grow * k / 2., color); }
    }
    let mut mesh = egui::Mesh::default();
    for (q, part) in body.iter().zip([0., 1., 0.75, 0.75]) {
        let mix = |a: f32, b: f32| (a + (b - a) * part) as u8;
        mesh.colored_vertex(*q, Color32::from_rgb(mix(64., 153.), mix(140., 77.), 255).gamma_multiply(seen));
    }
    mesh.add_triangle(0, 3, 2);
    mesh.add_triangle(0, 2, 1);
    p.add(Shape::mesh(mesh));
}

/// The island, a little smaller than the real one: the bird comes, it opens, is typed into, works, and is done.
fn small_island(p: &Painter, mid: Pos2, t: f32) {
    const HIGH: f32 = 34.;
    let asked = "put these receipts in a sheet";
    let wide = p.layout_no_wrap(asked.into(), medium(12.5), IVORY).size().x.ceil() + 84.;
    let widths = [(0.75, 0.3, 76.), (1.35, 0.25, wide), (3.1, 0.25, 136.), (6.05, 0.25, 76.)];
    let now = way(t, HIGH, &widths, EASY);
    let body = Rect::from_center_size(mid, vec2(now, HIGH));
    let seen = way(t, 0., &[(0.66, 0.1, 1.)], EASY);
    p.rect(body, HIGH / 2., NIGHT.gamma_multiply(seen), Stroke::new(1., IVORY.gamma_multiply(0.45 * seen)), StrokeKind::Inside);
    let light = shows(t, 3.35, 6., 0.15);
    if light > 0. {
        let x = way(t, 0., &[(3.3, 0.6, 136.), (4., 0.6, 0.), (4.7, 0.6, 136.), (5.4, 0.6, 0.)], LEVEL);
        let y = way(t, 0., &[(3.9, 0.1, HIGH), (4.6, 0.1, 0.), (5.3, 0.1, HIGH), (6., 0.1, 0.)], LEVEL);
        island::spot(p, body, IVORY.gamma_multiply(light), body.min + vec2(x * now / 136., y));
    }
    let inside = p.with_clip_rect(body.shrink2(vec2(32., 0.)).intersect(p.clip_rect()));
    let typing = shows(t, 1.5, 3.05, 0.08);
    if typing > 0. {
        let count = (((t - 1.65) / 1.15).clamp(0., 1.) * asked.len() as f32) as usize;
        text(&inside, pos2(mid.x - wide / 2. + 34., mid.y), Align2::LEFT_CENTER, &asked[..count], medium(12.5), IVORY.gamma_multiply(typing));
    }
    let works = shows(t, 3.3, 6., 0.12);
    if works > 0. { text(&inside, pos2(mid.x - 34., mid.y), Align2::LEFT_CENTER, "Adding…", medium(12.5), IVORY.gamma_multiply(works)); }
    let knob = pos2(mid.x + (now / 2. - 17.) * if t < 0.75 { 0. } else { 1. }, mid.y);
    let mic = way(t, 0., &[(0.85, 0.15, 1.), (3.1, 0.1, 0.), (6.05, 0.15, 1.)], EASY);
    if mic > 0. { p.circle_filled(knob, 13., Color32::from_gray(43).gamma_multiply(mic)); island::mic(p, knob, 0.92, IVORY.gamma_multiply(mic)); }
    let stop = shows(t, 3.1, 6.05, 0.1);
    if stop > 0. { p.circle_filled(knob, 13., IVORY.gamma_multiply(stop)); p.rect_filled(Rect::from_center_size(knob, Vec2::splat(9.)), 2., NIGHT.gamma_multiply(stop)); }
    // The bird: from the left on to its place, and up out of the way of the tick.
    let left: Vec<(f32, f32, f32)> = std::iter::once((0., 0.7, 0.)).chain(widths.iter().map(|w| (w.0, w.1, 17. - w.2 / 2.))).collect();
    let there = way(t, 1., &[(6.2, 0.12, 0.), (8.1, 0.15, 1.)], EASY);
    if there > 0. {
        let mut p = p.clone();
        p.multiply_opacity(there);
        let beat = if t < 0.8 { let x = (t / 0.28).fract(); if x < 0.45 { x / 0.45 } else { (1. - x) / 0.55 } } else if (3.3..6.1).contains(&t) { island::beats(t as f64 - 3.3).0 } else { 0. };
        island::bird(&p, mid + vec2(way(t, -250., &left, EASY), way(t, 46., &[(0.1, 0.6, 0.), (6.2, 0.15, -7.), (8.1, 0.15, 0.)], EASY)), 19., beat, None);
    }
    let done = shows(t, 6.25, 8.05, 0.1);
    if done > 0. {
        let q = mid - vec2(21., 0.);
        let line = island::drawn(&[q + vec2(-5.5, 0.), q + vec2(-1.6, 3.9), q + vec2(5.6, -4.8)], curve(EASY, ((t - 6.28) / 0.26).clamp(0., 1.)));
        if line.len() > 1 { p.add(Shape::line(line, Stroke::new(2.4, LEAF.gamma_multiply(done)))); }
    }
}
/// What it says when it is done.
fn said(p: &Painter, mid: Pos2, t: f32) {
    let seen = shows(t, 6.5, 9.85, 0.12);
    if seen <= 0. { return; }
    let k = way(t, 0.86, &[(6.5, 0.28, 1.)], EASY);
    let words = p.layout_no_wrap("Done, $255.55 in total".into(), medium(12.5 * k), IVORY.gamma_multiply(seen));
    let body = Rect::from_center_size(mid, vec2(words.size().x + 26. * k, 32. * k));
    p.rect(body, 11. * k, NIGHT.gamma_multiply(seen), Stroke::new(1.2, IVORY.gamma_multiply(0.9 * seen)), StrokeKind::Inside);
    p.galley(body.center() - words.size() / 2., words, IVORY);
}

/// From this computer to the AI that was picked, or nowhere.
fn brain(p: &Painter, all: Rect, dim: bool, t: f32, name: &str, near: bool) {
    let mid = all.center().x;
    let place = |y: f32, sign: Sign, words: &str| {
        let tile = Rect::from_center_size(pos2(mid, all.top() + y), vec2(220., 56.));
        shadow(p, tile, 12, dim, false);
        p.rect_filled(tile, 12., if dim { Color32::from_gray(31) } else { Color32::WHITE });
        sign.draw(p, tile.left_center() + vec2(31., 0.), 23., ink(dim, 0.85));
        text(p, tile.left_center() + vec2(56., 0.), Align2::LEFT_CENTER, words, bold(14.), ink(dim, 1.));
    };
    if near {
        place(206., Sign::Laptop, "This computer");
        caption(p, all, 268., "It thinks on this computer.\nNothing you ask leaves it.", dim);
        return;
    }
    p.rect_filled(Rect::from_min_size(pos2(mid - 1., all.top() + 154.), vec2(2., 70.)), 1., ink(dim, 0.18));
    // Asked, and answered.
    p.circle_filled(pos2(mid, all.top() + way(t, 154., &[(0.1, 0.8, 224.), (1.3, 0.8, 154.)], SOFT)), 4., Color32::from_rgb(64, 128, 255));
    place(126., Sign::Laptop, "This computer");
    let plan = name == "Openfall";
    place(252., Sign::Mind, if name.is_empty() { "Your AI" } else if plan { "Your plan’s AI" } else { name });
    let to = if name.is_empty() { "the AI you pick" } else if plan { "your plan’s AI" } else { name };
    caption(p, all, 314., &format!("What you ask, and what I see for it,\ngoes to {to}.\n{}", if plan { "I keep none of it." } else { "I have no servers, and I collect nothing." }), dim);
}

/// The keys that open it, as they are pressed.
fn key_caps(p: &Painter, all: Rect, dim: bool, t: f32, keys: &str) {
    let mid = all.center().x;
    let keys: Vec<&str> = keys.split('-').filter(|k| !k.is_empty() && *k != "Off").collect();
    if keys.is_empty() {
        p.rect_filled(Rect::from_center_size(pos2(mid, all.top() + 236.), vec2(80., 36.)), 18., NIGHT);
        island::bird(p, pos2(mid - 22., all.top() + 236.), 20., 0., None);
        island::mic(p, pos2(mid + 22., all.top() + 236.), 1., IVORY);
    }
    let last = keys.len().saturating_sub(1);
    let widths: Vec<f32> = (0..keys.len()).map(|i| if i < last { 84. } else if last > 1 { 168. } else { 212. }).collect();
    let mut x = mid - (widths.iter().sum::<f32>() + 12. * last as f32) / 2.;
    for (i, (key, wide)) in keys.iter().zip(widths).enumerate() {
        // It goes down into its own edge.
        let down = way(t, 0., &[(0.7 + 0.25 * i as f32 / last.max(1) as f32, 0.08, 5.), (1.35, 0.14, 0.)], EASY);
        p.rect_filled(Rect::from_min_size(pos2(x, all.top() + 186.), vec2(wide, 88.)), 14., if dim { Color32::from_gray(18) } else { Color32::from_rgb(196, 200, 207) });
        let cap = Rect::from_min_size(pos2(x, all.top() + 180. + down), vec2(wide, 88.));
        p.rect_filled(cap, 14., if dim { Color32::from_gray(66) } else { Color32::WHITE });
        let word = key.to_lowercase();
        if i == last { text(p, pos2(cap.center().x, cap.bottom() - 20.), Align2::CENTER_CENTER, &word, medium(13.), ink(dim, 0.85)); }
        else { text(p, pos2(cap.left() + 13., cap.bottom() - 20.), Align2::LEFT_CENTER, &word, medium(13.), ink(dim, 0.85)); }
        x += wide + 12.;
    }
    caption(p, all, 304., &format!("{}\nSay “stop” or press Escape twice to stop me.", if keys.is_empty() { "I’m at the top of your screen." } else { "Opens me in any app." }), dim);
}
