//! Drawing on the overlay: arrows, lines, boxes, circles and labels placed on
//! elements or on points of the window. Nothing is sent to the app, so a
//! drawing needs no approval and no settle; it shows at once.
use super::*;

const SHAPES: [(&str, &str); 14] = [
    ("arrow", "arrow"), ("pointer", "arrow"), ("line", "line"), ("underline", "underline"),
    ("box", "rect"), ("rect", "rect"), ("rectangle", "rect"), ("square", "rect"), ("highlight", "rect"),
    ("circle", "ellipse"), ("ellipse", "ellipse"), ("oval", "ellipse"), ("text", "text"), ("clear", "clear"),
];
const COLORS: [&str; 11] = ["red", "blue", "green", "yellow", "orange", "purple", "pink", "teal", "white", "black", "gray"];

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
    pub(crate) fn landmarks(&self, area: Area) -> Result<Vec<Node>> { self.desk.landmarks(area) }

    pub(crate) fn visible_controls(&mut self, gate: &dyn Gate) -> Result<Vec<Node>> {
        if !self.attached { self.attach(None, gate)?; }
        if self.desk.elsewhere() { return Err("Window not visible".into()); }
        let nodes = self.peek(gate)?;
        self.adopt(nodes);
        let mut nodes = self.nodes.iter().filter(|n| n.rect.is_some()).cloned().collect::<Vec<_>>();
        for n in &mut nodes {
            if n.name.is_empty() && !n.edit && !risk::secret(n) { n.name.clone_from(&n.value); }
        }
        Ok(nodes)
    }

    pub(crate) fn visible_picture(&mut self) -> Result<Option<Shot>> {
        if self.check_instance().is_err() { return Ok(None); }
        if !self.desk.pictured() {
            if cfg!(target_os = "macos") && !self.demo && std::env::var_os("OPENFALL_BAR_STATUS").is_some() {
                return Err("Allow Screen Recording in System Settings → Privacy & Security → Screen Recording.".into());
            }
            return Ok(None);
        }
        match self.desk.capture(true) {
            Ok(shot) => Ok(Some(shot)),
            Err(e) if e.contains("Screen Recording") => Err(e),
            Err(_) => Ok(None),
        }
    }

    pub(crate) fn picture_labels(&mut self, shot: &Shot) -> Vec<Node> {
        let labels = self.desk.words(shot);
        let mut out: Vec<_> = sight::unlisted(&labels, &self.nodes, shot.rect).into_iter().filter_map(|l| {
            let name = format!("{} beside {}", l.text, l.near?.of?);
            Some(Node { rect: Some(l.rect), ..Node::new("", "seen", &name, "") })
        }).collect();
        out.extend(labels.into_iter().map(|(name, r)| Node { rect: Some(r), ..Node::new("", "seen", &name, "") }));
        out
    }

    pub(crate) fn point_rows(&self, nodes: &[Node]) -> String {
        nodes.iter().take(LIMIT).enumerate().map(|(i,n)| self.filtered(i + 1, n)).collect::<Vec<_>>().join("\n")
    }

    pub(crate) fn still_visible(&self, r: [f64; 4]) -> bool {
        let [x,y] = center(r);
        self.check_instance().is_ok() && self.desk.exposed((x,y))
    }

    /// Read-only desktop surface rows (Dock, menu bar, desktop, windows behind) for showing requests.
    pub fn surface_rows(&mut self, request: &str) -> Vec<String> {
        self.landmarks.clear();
        if !self.show_only() { return vec![]; }
        let low = crate::agent::guard::pointing_words(request);
        let mut areas = vec![];
        if low.split_whitespace().any(|w| w == "dock") { areas.push(Area::Dock); }
        if ["menu bar", "menubar", "status bar", "up top", "at the top", "in the menu", "on the menu"].iter().any(|k| low.contains(k)) {
            areas.push(Area::Menu);
        }
        if low.contains("desktop") { areas.push(Area::Desktop); }
        if low.contains("window behind") || low.contains("other window") { areas.push(Area::Screen); }
        if areas.is_empty() && !self.attached {
            areas.extend([Area::Desktop, Area::Dock, Area::Menu, Area::Screen]);
        }
        let mut out = vec![];
        for area in areas {
            let place = match area {
                Area::Dock => "Dock",
                Area::Menu => "Menu bar",
                Area::Desktop => "Desktop",
                Area::Screen => "other window",
            };
            let Ok(nodes) = self.desk.landmarks(area) else { continue };
            for (i, n) in nodes.into_iter().filter(|n| n.rect.is_some() && !n.name.trim().is_empty()).take(60).enumerate() {
                let id = self.id_of(&format!("landmark:{place}:{i}:{}:{}", n.role, n.name));
                out.push(format!("#{id} {} {:?} ({place})", n.role, self.disclosure.mask(&n.name)));
                self.landmarks.push((id, area, n));
            }
        }
        out
    }

    pub fn marks_landmark(&self, step: &Step) -> bool {
        let has = |id: usize| self.landmarks.iter().any(|(i, _, _)| *i == id);
        match step {
            Step::Point { id, .. } => has(*id),
            Step::Draw { a, b, .. } => [a, b].into_iter().flatten().any(|p| matches!(p, Anchor::Id(id) if has(*id))),
            _ => false,
        }
    }

    /// Resolve a fresh screen rect for any markable id: desktop landmark, OCR seen label, or native control.
    pub(super) fn target_rect(&mut self, id: usize, gate: &dyn Gate) -> Result<([f64; 4], String, String, Option<Area>)> {
        if let Some((_, area, n)) = self.landmarks.iter().find(|(i, _, _)| *i == id).cloned() {
            let mut hits = self.desk.landmarks(area)?.into_iter().filter(|f| f.name == n.name && f.role == n.role);
            let rect = hits.next().and_then(|f| f.rect).filter(|_| hits.next().is_none())
                .ok_or_else(|| format!("#{id} is missing or ambiguous now"))?;
            return Ok((rect, n.name, n.role, Some(area)));
        }
        if let Some(s) = self.seen(id).cloned() {
            return Ok((s.rect, s.text, "seen".into(), None));
        }
        let nodes = self.read(gate)?;
        self.adopt(nodes);
        let i = self.index(id)?;
        let n = &self.nodes[i];
        let rect = n.rect.ok_or_else(|| format!("#{id} has no screen bounds (no screen position)"))?;
        Ok((rect, n.name.clone(), n.role.clone(), None))
    }

    /// The screen rect of a drawing anchor. Percent points become a small box.
    fn anchor_rect(&mut self, a: Anchor, gate: &dyn Gate) -> Result<([f64; 4], Option<(usize, String, String, Option<Area>)>)> {
        match a {
            Anchor::Id(id) => {
                let (rect, name, role, area) = self.target_rect(id, gate)?;
                Ok((rect, Some((id, name, role, area))))
            }
            Anchor::Pct(x, y) => {
                let w = crate::ui::show::tracked().ok_or("No window to draw on. Name an element instead.")?;
                Ok(([w[0] + w[2] * x / 100. - 1., w[1] + w[3] * y / 100. - 1., 2., 2.], None))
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
        let first = a.map(|a| self.anchor_rect(a, gate)).transpose()?;
        let second = b.map(|b| self.anchor_rect(b, gate)).transpose()?;
        let first_rect = first.as_ref().map(|(r, _)| *r);
        let second_rect = second.as_ref().map(|(r, _)| *r);
        let mut s = match (shape.as_str(), first_rect, second_rect) {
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
        if self.show_only() && !self.show.can_draw() { return Err("I couldn't mark it on screen.".into()); }
        // One after the other, as they are read: all at once nobody knows where to look first.
        if self.explaining {
            while let Some(left) = self.read_until.and_then(|t| t.checked_duration_since(Instant::now())) { gate.sleep(left.min(Duration::from_millis(50)))?; }
            self.read_until = Some(Instant::now() + Duration::from_millis((500 + 260 * text.split_whitespace().count() as u64).min(2200)));
        }
        self.show.draw(vec![s]);
        if let Some((rect, Some((id, name, role, area)))) = second.or(first) {
            self.last_mark = Some(crate::agent::Marked { id: Some(id), name, role, rect, app: self.app_name(), area, at: Instant::now() });
        }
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
