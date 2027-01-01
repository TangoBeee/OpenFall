//! The bird on its way to and from the island. Here y grows down the screen.
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use super::{demo::curve, island};
use egui::{vec2, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};

pub(super) const LEAVES: f64 = 0.72;
const TAKE_OFF: f64 = 0.15;
const STEPS: usize = 96;

pub(super) struct Flight {
    pub sky: Rect,
    nest: Pos2,
    width: Option<f32>,
    seconds: f64,
    climb: f32,
    points: [Vec2; STEPS + 1],
    distances: [f32; STEPS + 1],
}

struct Bird { at: Pos2, tilt: f32, side: f32, alpha: f32, beat: f32, bob: f32 }

fn wings(t: f64) -> (f32, f32) {
    let phase = (t / 0.28).fract() as f32;
    let rise = |peak: f32| curve([0.42, 0., 0.58, 1.], if phase < peak { phase / peak } else { (1. - phase) / (1. - peak) });
    (rise(0.45), 1.5 * rise(0.4))
}

impl Flight {
    pub fn arrive(nest: Pos2) -> Self {
        let start = vec2(-430., 30.);
        let climb = start.y.atan2(start.x.abs()) / std::f32::consts::FRAC_PI_2;
        let swing = 70. * climb;
        let first = start * vec2(0.65, 0.9) + vec2(swing * 0.5, 24.);
        let second = start * vec2(0.16, 0.12) + vec2(swing - 16., 48.);
        let sky = Rect::from_points(&[nest + start, nest + first, nest + second, nest]).expand(30.);
        Self::new(nest, sky, None, (0.34 + start.length() as f64 / 1700.).min(0.75), climb, [start, first, second, Vec2::ZERO])
    }

    pub fn leave(nest: Pos2, width: f32) -> Self {
        let sky = Rect::from_center_size(nest, vec2(width + 16., island::HIGH + 24.))
            .union(Rect::from_min_size(nest - vec2(0., 80.), vec2(340., 140.)));
        Self::new(nest, sky, Some(width), LEAVES - 0.17, 0., [Vec2::ZERO, vec2(46., 44.), vec2(150., 26.), vec2(300., -62.)])
    }

    // Pace by distance along the curve, not by the distance between its handles.
    fn new(nest: Pos2, sky: Rect, width: Option<f32>, seconds: f64, climb: f32, [a, b, c, d]: [Vec2; 4]) -> Self {
        let points = std::array::from_fn(|i| {
            let t = i as f32 / STEPS as f32;
            let u = 1. - t;
            a * (u * u * u) + b * (3. * u * u * t) + c * (3. * u * t * t) + d * (t * t * t)
        });
        let mut distances = [0.; STEPS + 1];
        for i in 1..=STEPS { distances[i] = distances[i - 1] + (points[i] - points[i - 1]).length(); }
        Self { sky, nest, width, seconds, climb, points, distances }
    }

    fn along(&self, t: f32, pace: [f32; 4]) -> Pos2 {
        if t <= 0. { return self.nest + self.points[0]; }
        if t >= 1. { return self.nest + self.points[STEPS]; }
        let d = curve(pace, t) * self.distances[STEPS];
        let i = self.distances.partition_point(|&s| s < d).clamp(1, STEPS);
        let part = (d - self.distances[i - 1]) / (self.distances[i] - self.distances[i - 1]);
        self.nest + egui::lerp(self.points[i - 1]..=self.points[i], part)
    }

    pub fn leaving(&self) -> bool { self.width.is_some() }
    pub fn waiting(&self, t: f64) -> bool { !self.leaving() && t < self.seconds }
    pub fn done(&self, t: f64) -> bool { t >= if self.leaving() { LEAVES - 0.02 } else { self.seconds + 0.08 } }

    fn bird(&self, t: f64) -> Bird {
        let (beat, bob) = wings(t);
        let tilt = |x: f32, a, b, [p, q, r, s]: [f32; 4]| {
            if x < a { p + (q - p) * x / a } else if x < b { q + (r - q) * (x - a) / (b - a) } else { r + (s - r) * (x - b) / (1. - b) }
        };
        if let Some(width) = self.width {
            let x = ((t - TAKE_OFF) / self.seconds).clamp(0., 1.) as f32;
            let at = if t < TAKE_OFF { self.nest - vec2((width / 2. - 18.) * island::left(t, 0.2), 0.) }
                else { self.along(x, [0.45, 0.1, 0.8, 0.75]) };
            Bird { at, tilt: tilt(x, 0.25, 0.7, [0., 0.5, -0.1, -0.25]), side: 20.,
                alpha: ((LEAVES - 0.02 - t) / 0.12).clamp(0., 1.) as f32, beat, bob }
        } else {
            let x = (t / self.seconds).clamp(0., 1.) as f32;
            let c = self.climb;
            let end = self.seconds + 0.08;
            Bird { at: self.along(x, [0.3, 0.4, 0.35, 1.]), tilt: tilt(x, 0.35, 0.75, [0.35 - 0.35 * c, 0.2 - 0.5 * c, -0.3 - 0.6 * c, 0.]),
                side: 20. + 14. * island::left(t, self.seconds), alpha: (t / (0.1 * end)).min((end - t) / 0.08).clamp(0., 1.) as f32, beat, bob }
        }
    }

    pub fn draw(&self, p: &Painter, t: f64) {
        let mut p = p.clone();
        if let Some(width) = self.width.filter(|_| t < 0.26) {
            let mut pill = p.clone();
            pill.multiply_opacity(((0.26 - t) / 0.12).min(1.) as f32);
            let scale = 0.4 + 0.6 * island::left(t - 0.14, 0.2);
            let wide = island::HIGH + (width - island::HIGH) * island::left(t, 0.2);
            let body = Rect::from_center_size(self.nest - self.sky.min.to_vec2(), vec2(wide, island::HIGH) * scale);
            pill.rect(body, body.height() / 2., island::NIGHT, Stroke::new(1., island::IVORY.gamma_multiply(0.45)), StrokeKind::Inside);
        }
        let bird = self.bird(t);
        p.multiply_opacity(bird.alpha);
        island::bird(&p, bird.at - self.sky.min.to_vec2() - vec2(0., bird.bob), bird.side, bird.beat, Some(bird.tilt));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn from_the_sky_to_the_island_and_away() {
        let nest = pos2(-620., 28.);
        let f = Flight::arrive(nest);
        assert_eq!(f.bird(0.).at, nest + vec2(-430., 30.));
        assert_eq!(f.bird(0.).side, 34.);
        assert_eq!(f.bird(0.).alpha, 0.);
        assert!(f.waiting(f.seconds - 0.001));
        assert!(!f.waiting(f.seconds));
        assert_eq!(f.bird(f.seconds).at, nest);
        assert_eq!(f.bird(f.seconds).side, 20.);
        assert_eq!(f.bird(f.seconds).alpha, 1.);
        assert!(f.done(f.seconds + 0.08));
        let f = Flight::leave(nest, 380.);
        assert_eq!(f.bird(0.).at, nest - vec2(172., 0.));
        assert_eq!(f.bird(TAKE_OFF).at, nest);
        assert_eq!(f.bird(0.7).at, nest + vec2(300., -62.));
        assert!(!f.done(0.699));
        assert!(f.done(0.7));
        assert_eq!(wings(0.28 * 0.45).0, 1.);
        assert_eq!(wings(0.28 * 0.4).1, 1.5);
    }

    #[test]
    fn the_painted_wings_and_fold_fit_the_same_window_throughout() {
        let ctx = egui::Context::default();
        let nest = pos2(-900., 28.);
        for flight in [Flight::arrive(nest), Flight::leave(nest, island::MOST)] {
            let room = Rect::from_min_size(Pos2::ZERO, flight.sky.size());
            for i in 1..=40 {
                let t = i as f64 / 60.;
                let input = egui::RawInput { screen_rect: Some(room), ..Default::default() };
                let out = ctx.run(input, |ctx| flight.draw(&ctx.debug_painter(), t));
                let parts = ctx.tessellate(out.shapes, out.pixels_per_point);
                assert!(!parts.is_empty());
                for part in parts {
                    if let egui::epaint::Primitive::Mesh(mesh) = part.primitive {
                        assert!(mesh.vertices.iter().all(|v| room.contains(v.pos)), "at {t}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_frame_fits_and_a_late_frame_always_finishes() {
        let nest = pos2(1032., -800.);
        for f in [Flight::arrive(nest), Flight::leave(nest, island::HIGH), Flight::leave(nest, island::MOST)] {
            let mut last = f.bird(0.).at;
            for i in 0..=44 {
                let t = i as f64 / 60.;
                let bird = f.bird(t);
                let center = bird.at - vec2(0., bird.bob);
                assert!(f.sky.contains_rect(Rect::from_center_size(center, Vec2::splat(bird.side + 5.))));
                // The spring is fastest at 1/40 s. The two timing curves peak below 1.99 and 1.45 times mean speed.
                let speed = if f.leaving() && t <= TAKE_OFF {
                    (f.width.unwrap() / 2. - 18.) * 40. / std::f32::consts::E
                } else { f.distances[STEPS] / f.seconds as f32 * if f.leaving() { 1.45 } else { 1.99 } };
                assert!(last.distance(bird.at) <= speed / 60. + 0.05, "at {t}: {last:?} to {:?}", bird.at);
                last = bird.at;
            }
            assert!(f.done(LEAVES));
            assert!(f.done(3600.));
            assert_eq!(f.bird(3600.).at, last);
            assert_eq!(f.bird(3600.).alpha, 0.);
        }
    }
}
