//! What is drawn on the screen, as outlines a window can be cut to.
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{Color32, Pos2, Rect, Shape};

/// Around everything that is drawn, in points: where transparency does not work, the rest of the window would be a black screen.
/// A line is only as wide as it is, so what stands inside a ring or a frame stays visible.
pub(super) fn outline(shape: &Shape, out: &mut Vec<Vec<Pos2>>) {
    let seen = |c: Color32| c.a() > 40;
    let corners = |r: Rect| vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let mut line = |points: &[Pos2], closed: bool, wide: f32| {
        let half = wide / 2. + 1.;
        let last = points.last().filter(|_| closed).zip(points.first()).map(|(a, b)| [*a, *b]);
        for [a, b] in points.windows(2).map(|p| [p[0], p[1]]).chain(last) {
            let along = (b - a).normalized() * half;
            let side = along.rot90();
            out.push(vec![a - along + side, b + along + side, b + along - side, a - along - side]);
        }
    };
    match shape {
        Shape::Vec(all) => for s in all { outline(s, out); },
        Shape::LineSegment { points, stroke } if seen(stroke.color) => line(points, false, stroke.width),
        Shape::Path(p) => {
            if !matches!(p.stroke.color, egui::epaint::ColorMode::Solid(c) if !seen(c)) && p.stroke.width > 0. { line(&p.points, p.closed, p.stroke.width); }
            if seen(p.fill) { out.push(p.points.clone()); }
        }
        Shape::Circle(c) => {
            let ring: Vec<Pos2> = (0..32).map(|i| c.center + egui::Vec2::angled(i as f32 * std::f32::consts::TAU / 32.) * (c.radius + if seen(c.fill) { 1. } else { 0. })).collect();
            if seen(c.stroke.color) && c.stroke.width > 0. { line(&ring, true, c.stroke.width); }
            if seen(c.fill) { out.push(ring); }
        }
        Shape::Rect(r) => {
            if seen(r.stroke.color) && r.stroke.width > 0. { line(&corners(r.rect.expand(r.stroke.width / 2.)), true, r.stroke.width * 2.); }
            if seen(r.fill) { out.push(rounded(r.rect.expand(1.), f32::from(r.corner_radius.nw))); }
        }
        Shape::Text(t) => out.push(corners(t.visual_bounding_rect().expand(2.))),
        Shape::Mesh(m) => out.push(corners(m.calc_bounds())),
        Shape::Noop | Shape::LineSegment { .. } => {}
        other => out.push(corners(other.visual_bounding_rect())),
    }
}
fn rounded(r: Rect, round: f32) -> Vec<Pos2> {
    let round = round.min(r.width() / 2.).min(r.height() / 2.);
    let inner = r.shrink(round);
    [inner.right_bottom(), inner.left_bottom(), inner.left_top(), inner.right_top()].iter().enumerate()
        .flat_map(|(k, at)| (0..5).map(move |i| *at + egui::Vec2::angled((k as f32 + i as f32 / 4.) * std::f32::consts::FRAC_PI_2) * round)).collect()
}

#[test]
fn only_what_is_drawn_is_there_of_the_window() {
    use egui::{pos2, vec2, Stroke};
    const ACCENT: Color32 = Color32::from_rgb(255, 122, 69);
    let inside = |shape: Shape, at: Pos2| {
        let mut all = vec![];
        outline(&shape, &mut all);
        all.iter().any(|p| (0..p.len()).filter(|&i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            (a.y > at.y) != (b.y > at.y) && at.x < (b.x - a.x) * (at.y - a.y) / (b.y - a.y) + a.x
        }).count() % 2 == 1)
    };
    let r = Rect::from_min_size(pos2(100., 100.), vec2(200., 60.));
    let frame = Shape::rect_stroke(r, 6., Stroke::new(2.5, ACCENT), egui::StrokeKind::Outside);
    assert!(inside(frame.clone(), pos2(200., 99.)) && inside(frame.clone(), pos2(301., 130.)));
    assert!(!inside(frame, r.center()), "the button in the frame is to be seen");
    assert!(!inside(Shape::rect_filled(r, 6., ACCENT.gamma_multiply(0.08)), r.center()));
    assert!(inside(Shape::rect_filled(r, 10., ACCENT), r.center()) && !inside(Shape::rect_filled(r, 10., ACCENT), pos2(100., 100.)));
    let ring = Shape::circle_stroke(pos2(50., 50.), 30., Stroke::new(3., ACCENT));
    assert!(inside(ring.clone(), pos2(80., 50.)) && !inside(ring, pos2(50., 50.)));
    let line = Shape::line_segment([pos2(0., 0.), pos2(100., 100.)], Stroke::new(3., ACCENT));
    assert!(inside(line.clone(), pos2(50., 50.)) && !inside(line, pos2(80., 20.)));
    let arrow = Shape::convex_polygon([(0., 0.), (0., 17.), (4.5, 13.), (7.5, 20.), (10., 19.), (7., 12.), (13., 12.)].map(|(x, y)| pos2(x, y)).to_vec(), ACCENT, Stroke::new(1.5, Color32::WHITE));
    assert!(inside(arrow.clone(), pos2(3., 8.)) && !inside(arrow, pos2(11., 4.)));
    assert!(!inside(Shape::circle_filled(pos2(5., 5.), 9., Color32::TRANSPARENT), pos2(5., 5.)));
}
