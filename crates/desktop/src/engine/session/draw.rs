//! Drawing on the overlay: arrows, lines, boxes, circles and labels placed on
//! elements or on points of the window. Nothing is sent to the app, so a
//! drawing needs no approval and no settle; it shows at once.
use super::*;

const SHAPES: [(&str, &str); 14] = [
    ("arrow", "arrow"), ("pointer", "arrow"), ("line", "line"), ("underline", "underline"),
    ("box", "rect"), ("rect", "rect"), ("rectangle", "rect"), ("square", "rect"), ("highlight", "rect"),
    ("circle", "ellipse"), ("ellipse", "ellipse"), ("oval", "ellipse"), ("text", "text"), ("clear", "clear"),
];
const COLORS: [&str; 10] = ["red", "blue", "green", "yellow", "orange", "purple", "pink", "white", "black", "gray"];

/// The canonical shape for a name the model wrote.
pub fn shape_name(name: &str) -> Result<String> {
    let n = name.trim().to_lowercase();
    SHAPES.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string())
        .ok_or(format!("Unknown shape {name:?}. Use arrow, line, underline, box, circle, text or clear."))
}

/// A color word the overlay knows, or a #RRGGBB value.
pub fn draw_color(word: &str) -> bool {
    COLORS.contains(&word) || (word.len() == 7 && word.starts_with('#') && word[1..].chars().all(|c| c.is_ascii_hexdigit()))
}

fn center(r: [f64; 4]) -> [f64; 2] {
    [r[0] + r[2] / 2., r[1] + r[3] / 2.]
}
fn grow(r: [f64; 4], by: f64) -> [f64; 4] {
    [r[0] - by, r[1] - by, r[2] + 2. * by, r[3] + 2. * by]
}

impl Session {
    /// The screen rect of a drawing anchor. Percent points become a small box.
    fn anchor_rect(&self, a: Anchor) -> Result<[f64; 4]> {
        match a {
            Anchor::Id(id) => self.nodes[self.index(id)?].rect.ok_or(format!("#{id} has no screen position")),
            Anchor::Pct(x, y) => {
                let w = crate::ui::show::tracked().ok_or("No window to draw on. Name an element instead.")?;
                Ok([w[0] + w[2] * x / 100. - 1., w[1] + w[3] * y / 100. - 1., 2., 2.])
            }
        }
    }

    pub(super) fn draw(&mut self, step: &Step, gate: &dyn Gate) -> Result<Value> {
        let Step::Draw { shape, a, b, text, color } = step else { return Err("Not a drawing".into()) };
        gate.check()?;
        if shape == "clear" {
            self.show.clear();
            return Ok(json!({"verified": true, "cleared": true}));
        }
        if self.nodes.is_empty() {
            let nodes = self.read(gate)?;
            self.adopt(nodes);
        }
        let first = a.map(|a| self.anchor_rect(a)).transpose()?;
        let second = b.map(|b| self.anchor_rect(b)).transpose()?;
        let mut s = match (shape.as_str(), first, second) {
            ("arrow" | "line", Some(p), Some(q)) => json!({"kind": shape, "from": center(p), "to": edge_toward(q, center(p))}),
            // One place: an arrow comes in from the upper left and stops at its edge.
            ("arrow", Some(p), None) => {
                let c = center(p);
                let from = [c[0] - 150., c[1] - 110.];
                json!({"kind": "arrow", "from": from, "to": edge_toward(p, from)})
            }
            ("underline", Some(p), _) => json!({"kind": "line", "from": [p[0], p[1] + p[3] + 3.], "to": [p[0] + p[2], p[1] + p[3] + 3.]}),
            ("rect", Some(p), _) => json!({"kind": "rect", "rect": grow(p, if p[2] < 4. { 40. } else { 6. })}),
            ("ellipse", Some(p), _) => json!({"kind": "ellipse", "rect": grow(p, if p[2] < 4. { 36. } else { p[3].min(p[2]) * 0.25 + 8. })}),
            ("text", Some(p), _) => json!({"kind": "text", "from": [p[0], (p[1] - 30.).max(0.)], "text": text}),
            ("text", None, _) => {
                let w = crate::ui::show::tracked().ok_or("No window to write on")?;
                json!({"kind": "text", "from": [w[0] + 24., w[1] + 48.], "text": text})
            }
            (_, None, _) => return Err(format!("{shape} needs a place: an element id like #12, or a point like 30,40 (percent of the window)")),
            (_, Some(_), None) => return Err(format!("{shape} needs two places: draw {shape} #12 to #30")),
            _ => return Err("Unknown shape".into()),
        };
        if shape != "text" && !text.is_empty() {
            s["text"] = json!(text);
        }
        if let Some(c) = color {
            s["color"] = json!(c);
        }
        self.show.draw(vec![s]);
        Ok(json!({"verified": true, "drawn": shape}))
    }
}

/// Where a line from `from` meets the border of `r`, so arrows stop at the element instead of covering it.
fn edge_toward(r: [f64; 4], from: [f64; 2]) -> [f64; 2] {
    let c = center(r);
    let (dx, dy) = (from[0] - c[0], from[1] - c[1]);
    if dx == 0. && dy == 0. || r[2] < 4. {
        return c;
    }
    let (hw, hh) = (r[2] / 2. + 4., r[3] / 2. + 4.);
    let t = (hw / dx.abs().max(1e-9)).min(hh / dy.abs().max(1e-9)).min(1.);
    [c[0] + dx * t, c[1] + dy * t]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shapes_and_colors() {
        assert_eq!(shape_name("Circle").unwrap(), "ellipse");
        assert_eq!(shape_name("highlight").unwrap(), "rect");
        assert!(shape_name("star").is_err());
        assert!(draw_color("red") && draw_color("#ff8800") && !draw_color("#12"));
    }
    #[test]
    fn arrows_stop_at_the_edge() {
        let end = edge_toward([100., 100., 40., 20.], [0., 110.]);
        assert!((end[0] - 96.).abs() < 0.01 && (end[1] - 110.).abs() < 0.01);
    }
}
