//! Emojis in colour, like the Mac has them: egui's own letters have one colour only. Each emoji in a text is replaced by
//! a letter that is empty and as wide as the picture (`mark`). When a window is done, the picture from the computer's own
//! emoji font is laid over that place (`paint`), so no text in the bar has to know about it.
#[cfg(not(target_os = "macos"))]
use eframe::egui;
use egui::{pos2, vec2, Color32, FontData, LayerId, Rect, Shape, TextureHandle, TextureOptions};
use std::{collections::HashMap, sync::{Arc, Mutex}};
use ttf_parser::{colr::{ClipBox, CompositeMode, GradientExtend, GradientStopsIter, Paint, Painter}, Face, GlyphId, OutlineBuilder, RgbaColor, Transform};

/// The empty letters: a range that no font of ours uses for anything else.
const FIRST: u32 = 0xF100;
const ROOM: u32 = 0x400;
/// How wide the empty letter is and how large the picture, as parts of the size of the letters.
const WIDE: f32 = 1.26;
const SIDE: f32 = 1.18;
/// The middle of the picture above the line the letters stand on.
const MIDDLE: f32 = 0.35;

/// What was said, and what the font draws for it. Its place in the list is its letter.
static KNOWN: Mutex<Vec<(String, GlyphId)>> = Mutex::new(vec![]);
/// Said, but not in the font.
static MISSING: Mutex<Vec<String>> = Mutex::new(vec![]);

/// The bytes of the computer's own emoji font. They are not kept: it is large, and a new emoji is rare.
fn font() -> Option<Vec<u8>> {
    #[cfg(test)]
    if let Some(file) = std::env::var_os("OPENFALL_EMOJI") { return std::fs::read(file).ok(); }
    #[cfg(windows)]
    { std::fs::read(std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"Fonts\seguiemj.ttf")).ok() }
    #[cfg(target_os = "linux")]
    {
        static FILE: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
        let file = FILE.get_or_init(|| {
            let out = std::process::Command::new("fc-match").args(["-f", "%{file}\n%{color}", "emoji:color=true"]).output().ok()?;
            let said = String::from_utf8(out.stdout).ok()?;
            let (file, color) = said.split_once('\n')?;
            (color.trim() == "True").then(|| file.into())
        });
        std::fs::read(file.as_ref()?).ok()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    { None }
}

/// A font in which every letter of our range is empty, and nothing else is in it.
pub(super) fn blank() -> FontData {
    let be = |all: &[u16]| all.iter().flat_map(|n| n.to_be_bytes()).collect::<Vec<u8>>();
    let long = |n: u32| n.to_be_bytes();
    // One thousand units to the size of the letters, as high and as deep as our own.
    let mut head = be(&[1, 0, 1, 0]);
    head.extend([long(0), long(0x5F0F_3CF5)].concat());
    head.extend(be(&[0, 1000]));
    head.extend([0; 16]);
    head.extend(be(&[0, 0, 0, 0, 0, 8, 2, 0, 0]));
    let wide = (WIDE * 1000.) as u16;
    let mut hhea = be(&[1, 0, 968, (-242i16) as u16, 0, wide]);
    hhea.extend([0; 22]);
    hhea.extend(be(&[2]));
    let mut maxp = long(0x5000).to_vec();
    maxp.extend(be(&[2]));
    let mut cmap = be(&[0, 1, 3, 10]);
    cmap.extend(long(12));
    cmap.extend(be(&[13, 0]));
    for n in [28, 0, 1, FIRST, FIRST + ROOM - 1, 1] { cmap.extend(long(n)); }
    let tables = [(b"cmap", cmap), (b"head", head), (b"hhea", hhea), (b"hmtx", be(&[wide, 0, wide, 0])), (b"maxp", maxp)];
    let mut out = long(0x0001_0000).to_vec();
    out.extend(be(&[tables.len() as u16, 64, 2, 16]));
    let mut at = 12 + 16 * tables.len();
    for (name, data) in &tables {
        out.extend_from_slice(*name);
        out.extend([long(0), long(at as u32), long(data.len() as u32)].concat());
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in tables {
        out.extend(&data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    FontData::from_owned(out)
}

/// Signs of older ranges that are pictures by themselves. Others are only with the sign after them that asks for it.
fn pictured(c: char) -> bool {
    matches!(c as u32, 0x1F004 | 0x1F0CF | 0x1F18E | 0x1F191..=0x1F19A | 0x1F1E6..=0x1F1FF | 0x1F201..=0x1F265 | 0x1F300..=0x1FAFF
        | 0x231A | 0x231B | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD | 0x25FE | 0x2614 | 0x2615 | 0x2648..=0x2653 | 0x267F | 0x2693 | 0x26A1 | 0x26AA | 0x26AB | 0x26BD | 0x26BE
        | 0x26C4 | 0x26C5 | 0x26CE | 0x26D4 | 0x26EA | 0x26F2 | 0x26F3 | 0x26F5 | 0x26FA | 0x26FD | 0x2705 | 0x270A | 0x270B | 0x2728 | 0x274C | 0x274E | 0x2753..=0x2755 | 0x2757
        | 0x2795..=0x2797 | 0x27B0 | 0x27BF | 0x2B1B | 0x2B1C | 0x2B50 | 0x2B55)
}
fn flag(c: char) -> bool { matches!(c as u32, 0x1F1E6..=0x1F1FF) }
/// How many of these signs are one emoji: a family is several people joined, a flag two letters. None where they begin none.
fn together(all: &[char]) -> Option<usize> {
    let (&first, next) = (all.first()?, all.get(1).copied());
    if matches!(first, '0'..='9' | '#' | '*') {
        let bare = next != Some('\u{fe0f}');
        return (all.get(if bare { 1 } else { 2 }) == Some(&'\u{20e3}')).then_some(if bare { 2 } else { 3 });
    }
    if flag(first) { return Some(if next.is_some_and(flag) { 2 } else { 1 }); }
    if !pictured(first) && !(next == Some('\u{fe0f}') && !first.is_ascii()) { return None; }
    let mut n = 1;
    while let Some(&c) = all.get(n) {
        match c as u32 {
            0xFE0F | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F => n += 1,
            0x200D if all.get(n + 1).is_some_and(|c| !c.is_whitespace()) => n += 2,
            _ => break,
        }
    }
    Some(n)
}

/// The one sign the font has for all of them, or the first of them where it has none for the whole.
fn sign(face: &Face, said: &str) -> Option<GlyphId> {
    let chars: Vec<char> = said.chars().filter(|c| *c != '\u{fe0f}').collect();
    let mut all: Vec<GlyphId> = chars.iter().filter_map(|c| face.glyph_index(*c)).collect();
    let first = face.glyph_index(*chars.first()?);
    if let Some(table) = face.tables().gsub {
        use ttf_parser::gsub::SubstitutionSubtable::{self, Ligature};
        for lookup in table.lookups {
            if all.len() < 2 { break; }
            for part in lookup.subtables.into_iter::<SubstitutionSubtable>() {
                let Ligature(joined) = part else { continue };
                let mut at = 0;
                while at < all.len() {
                    let set = joined.coverage.get(all[at]).and_then(|i| joined.ligature_sets.get(i));
                    let hit = set.and_then(|s| s.into_iter().find(|l| {
                        let n = l.components.len() as usize;
                        all.len() > at + n && l.components.into_iter().eq(all[at + 1..=at + n].iter().copied())
                    }));
                    if let Some(l) = hit { all.splice(at..=at + l.components.len() as usize, [l.glyph]); }
                    at += 1;
                }
            }
        }
    }
    // Two letters without a flag, and a number without its key, would only be half of what was meant.
    let whole = flag(chars[0]) || chars[0].is_ascii();
    let found = match all[..] { [one] if chars.len() > 1 || !whole => one, _ if whole => return None, _ => first? };
    (face.is_color_glyph(found) || face.glyph_raster_image(found, 64).is_some()).then_some(found)
}

/// The same text with an empty letter for each emoji. Those that the computer does not have stay as they are.
pub(super) fn mark(text: &str) -> String {
    if text.is_ascii() { return text.to_owned(); }
    let all: Vec<char> = text.chars().collect();
    let (mut out, mut at, mut bytes) = (String::with_capacity(text.len()), 0, None);
    while at < all.len() {
        let Some(n) = together(&all[at..]) else { out.push(all[at]); at += 1; continue };
        let said: String = all[at..at + n].iter().collect();
        at += n;
        match letter(&said, &mut bytes) { Some(c) => out.push(c), None => out.push_str(&said) }
    }
    out
}
fn letter(said: &str, bytes: &mut Option<Vec<u8>>) -> Option<char> {
    let (mut known, mut missing) = (KNOWN.lock().ok()?, MISSING.lock().ok()?);
    let as_letter = |n: usize| char::from_u32(FIRST + n as u32);
    if let Some(n) = known.iter().position(|(s, _)| s == said) { return as_letter(n); }
    if known.len() >= ROOM as usize || missing.iter().any(|s| s == said) { return None; }
    if bytes.is_none() { *bytes = font(); }
    let found = bytes.as_ref().and_then(|b| Face::parse(b, 0).ok()).and_then(|face| sign(&face, said));
    let Some(found) = found else { missing.push(said.to_owned()); return None };
    known.push((said.to_owned(), found));
    as_letter(known.len() - 1)
}
fn place(c: char) -> Option<usize> { (c as u32).checked_sub(FIRST).filter(|n| *n < ROOM).map(|n| n as usize) }
/// The text as it was: for copying, and for those who have it read to them.
pub(super) fn plain(text: &str) -> String {
    let Ok(known) = KNOWN.lock() else { return text.to_owned() };
    text.chars().map(|c| place(c).and_then(|n| known.get(n)).map_or_else(|| c.to_string(), |(s, _)| s.clone())).collect()
}

/// An emoji stays in the line of the word before it.
pub(super) fn held(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if place(c).is_some() && out.ends_with(' ') { out.pop(); out.push('\u{a0}'); }
        out.push(c);
    }
    out
}

/// Each picture in each size, in dots.
type Pictures = Arc<Mutex<HashMap<(usize, usize), Option<TextureHandle>>>>;

/// Lays the pictures over the empty letters of everything that was drawn in this turn.
pub(super) fn paint(ctx: &egui::Context) {
    if KNOWN.lock().map_or(true, |k| k.is_empty()) { return; }
    let k = ctx.pixels_per_point();
    let mut layers: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
    layers.push(LayerId::background());
    layers.sort_by_key(|l| (l.order, l.id.value()));
    layers.dedup();
    let pictures = ctx.data_mut(|d| d.get_temp_mut_or_default::<Pictures>(egui::Id::new("emojis")).clone());
    let mut wanted = vec![];
    ctx.graphics(|g| for layer in &layers {
        if let Some(list) = g.get(*layer) { for one in list.all_entries() { each(&one.shape, k, &mut |n, px, _, _| wanted.push((n, px))); } }
    });
    if wanted.is_empty() { return; }
    let Ok(mut have) = pictures.lock() else { return };
    let mut bytes = None;
    for key in wanted {
        have.entry(key).or_insert_with(|| {
            let glyph = KNOWN.lock().ok()?.get(key.0)?.1;
            if bytes.is_none() { bytes = font(); }
            let dots = draw(&Face::parse(bytes.as_ref()?, 0).ok()?, glyph, key.1)?;
            let pixels = dots.into_iter().map(|[r, g, b, a]| Color32::from_rgba_premultiplied(r, g, b, a)).collect();
            Some(ctx.load_texture("emoji", egui::ColorImage { size: [key.1; 2], pixels }, TextureOptions::LINEAR))
        });
    }
    ctx.graphics_mut(|g| for layer in &layers {
        let Some(list) = g.get_mut(*layer) else { continue };
        let many = list.all_entries().len();
        for i in 0..many {
            list.mutate_shape(egui::layers::ShapeIdx(i), |one| {
                let mut over = vec![];
                each(&one.shape, k, &mut |n, px, at, part| if let Some(Some(t)) = have.get(&(n, px)) {
                    over.push(Shape::image(t.id(), at, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE.gamma_multiply(part)));
                });
                if over.is_empty() { return; }
                over.insert(0, std::mem::replace(&mut one.shape, Shape::Noop));
                one.shape = Shape::Vec(over);
            });
        }
    });
}
/// Calls for each empty letter: which, how large in dots, where, and how much of it is to be seen.
fn each(shape: &Shape, k: f32, tell: &mut dyn FnMut(usize, usize, Rect, f32)) {
    match shape {
        Shape::Vec(all) => for one in all { each(one, k, tell); },
        Shape::Text(t) => {
            if t.galley.job.text.is_ascii() || t.angle != 0. { return; }
            let part = t.override_text_color.unwrap_or(t.fallback_color).a() as f32 / 255. * t.opacity_factor;
            for g in t.galley.rows.iter().flat_map(|r| &r.glyphs) {
                let Some(n) = place(g.chr) else { continue };
                let size = g.advance_width / WIDE;
                let px = (size * SIDE * k).round().max(1.);
                let middle = t.pos + g.pos.to_vec2() + vec2(g.advance_width / 2., -size * MIDDLE);
                // On whole dots, or it would be blurred.
                let at = pos2((middle.x * k - px / 2.).round(), (middle.y * k - px / 2.).round()) / k;
                tell(n, px as usize, Rect::from_min_size(at, vec2(px, px) / k), part);
            }
        }
        _ => {}
    }
}

/// One emoji as dots, its colours already multiplied by how much they cover.
fn draw(face: &Face, glyph: GlyphId, px: usize) -> Option<Vec<[u8; 4]>> {
    if face.is_color_glyph(glyph) {
        let em = face.units_per_em() as f32;
        let wide = face.glyph_hor_advance(glyph).map_or(em, f32::from);
        let (mut left, mut low, mut side) = (0., em * 0.36 - wide / 2., wide);
        // How far it really reaches. One that is given no box takes its own shape from a first, small drawing.
        let mut small = Easel::new(face, 32, [-em / 4., -em / 2., em * 2.]);
        face.paint_color_glyph(glyph, 0, RgbaColor::new(0, 0, 0, 255), &mut small)?;
        if let Some([l, t, r, b]) = small.reach() {
            let dot = em * 2. / 32.;
            let (l, r, t, b) = (-em / 4. + l * dot, -em / 4. + r * dot, em * 1.5 - t * dot, em * 1.5 - b * dot);
            side = (r - l).max(t - b).max(em * 0.9);
            (left, low) = ((l + r - side) / 2., (t + b - side) / 2.);
        }
        let mut easel = Easel::new(face, px, [left, low, side]);
        face.paint_color_glyph(glyph, 0, RgbaColor::new(0, 0, 0, 255), &mut easel)?;
        return Some(easel.sheets.pop()?.1.into_iter().map(|d| d.map(|n| (n * 255. + 0.5) as u8)).collect());
    }
    let image = face.glyph_raster_image(glyph, px.min(u16::MAX as usize) as u16)?;
    if image.format != ttf_parser::RasterImageFormat::PNG { return None; }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(image.data));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    // No emoji is larger, whatever the file says.
    let mut buffer = vec![0; reader.output_buffer_size().filter(|n| *n <= 4 << 20)?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let dots: Vec<[f32; 4]> = match info.color_type {
        png::ColorType::Rgba => buffer.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).map(covered).collect(),
        png::ColorType::GrayscaleAlpha => buffer.chunks_exact(2).map(|c| [c[0], c[0], c[0], c[1]]).map(covered).collect(),
        _ => return None,
    };
    if w == 0 || h == 0 || dots.len() < w * h { return None; }
    Some(smaller(&dots, w, h, px))
}
fn covered(c: [u8; 4]) -> [f32; 4] { let a = c[3] as f32 / 255.; [c[0] as f32 / 255. * a, c[1] as f32 / 255. * a, c[2] as f32 / 255. * a, a] }
/// Every dot of the small picture is the mean of all that lie under it, or small ones would flicker with lost dots.
fn smaller(dots: &[[f32; 4]], w: usize, h: usize, px: usize) -> Vec<[u8; 4]> {
    let step = w.max(h) as f32 / px as f32;
    let (x0, y0) = ((w as f32 - step * px as f32) / 2., (h as f32 - step * px as f32) / 2.);
    let under = |from: f32, most: usize| {
        let to = from + step;
        ((from.floor().max(0.) as usize)..(to.ceil().max(0.) as usize).min(most)).map(move |i| (i, (to.min(i as f32 + 1.) - from.max(i as f32)).max(0.)))
    };
    let mut out = Vec::with_capacity(px * px);
    for y in 0..px { for x in 0..px {
        let mut sum = [0f32; 4];
        for (j, b) in under(y0 + y as f32 * step, h) { for (i, a) in under(x0 + x as f32 * step, w) { for c in 0..4 { sum[c] += dots[j * w + i][c] * a * b; } } }
        out.push(sum.map(|n| (n / (step * step) * 255. + 0.5) as u8));
    } }
    out
}

/// A place in the plane of the letters.
type Spot = [f32; 2];
fn moved(t: &Transform, [x, y]: Spot) -> Spot { [t.a * x + t.c * y + t.e, t.b * x + t.d * y + t.f] }
fn after(a: &Transform, b: &Transform) -> Transform {
    let ([e, f], m) = (moved(a, [b.e, b.f]), |x: f32, y: f32| [a.a * x + a.c * y, a.b * x + a.d * y]);
    let ([aa, bb], [cc, dd]) = (m(b.a, b.b), m(b.c, b.d));
    Transform::new(aa, bb, cc, dd, e, f)
}
fn back(t: &Transform) -> Option<Transform> {
    let d = t.a * t.d - t.b * t.c;
    (d.abs() > 1e-12).then(|| Transform::new(t.d / d, -t.b / d, -t.c / d, t.a / d, (t.c * t.f - t.d * t.e) / d, (t.b * t.e - t.a * t.f) / d))
}

/// Paints the shapes of one coloured letter over each other.
struct Easel<'f> {
    face: &'f Face<'f>,
    px: usize,
    moves: Vec<Transform>,
    outline: Vec<f32>,
    clips: Vec<Vec<f32>>,
    sheets: Vec<(CompositeMode, Vec<[f32; 4]>)>,
}
impl<'f> Easel<'f> {
    /// `at`: the left and lower edge and the side of the square that is to be seen.
    fn new(face: &'f Face<'f>, px: usize, [left, low, side]: [f32; 3]) -> Self {
        let s = px as f32 / side;
        Self { face, px, moves: vec![Transform::new(s, 0., 0., -s, -left * s, (low + side) * s)], outline: vec![0.; px * px], clips: vec![], sheets: vec![(CompositeMode::SourceOver, vec![[0.; 4]; px * px])] }
    }
    fn now(&self) -> Transform { self.moves.last().copied().unwrap_or_default() }
    /// Left, top, right and bottom of what is on it, in dots.
    fn reach(&self) -> Option<[f32; 4]> {
        let dots = &self.sheets.first()?.1;
        let mut all: Option<[usize; 4]> = None;
        for (i, _) in dots.iter().enumerate().filter(|(_, d)| d[3] > 0.02) {
            let (x, y) = (i % self.px, i / self.px);
            all = Some(all.map_or([x, y, x + 1, y + 1], |a| [a[0].min(x), a[1].min(y), a[2].max(x + 1), a[3].max(y + 1)]));
        }
        all.map(|a| a.map(|n| n as f32))
    }
    fn clip(&mut self, mut mask: Vec<f32>) {
        if let Some(last) = self.clips.last() { for (m, l) in mask.iter_mut().zip(last) { *m *= l; } }
        self.clips.push(mask);
    }
    fn fill(&self, lines: &[(Spot, Spot)]) -> Vec<f32> {
        // One more dot at each side: what reaches out there would come back in on the next line.
        let (n, wide) = (self.px, self.px + 2);
        let mut paper = ab_glyph_rasterizer::Rasterizer::new(wide, n);
        let p = |[x, y]: Spot| ab_glyph_rasterizer::point((x + 1.).clamp(0., wide as f32 - 0.5), y);
        for (a, b) in lines { paper.draw_line(p(*a), p(*b)); }
        let mut mask = vec![0.; n * n];
        paper.for_each_pixel_2d(|x, y, part| if x >= 1 && (x as usize) <= n { mask[y as usize * n + x as usize - 1] = part.min(1.); });
        mask
    }
}
struct Lines { of: Transform, from: Spot, at: Spot, all: Vec<(Spot, Spot)> }
impl Lines {
    fn to(&mut self, p: Spot) { self.all.push((self.at, p)); self.at = p; }
    fn bend(&mut self, place: impl Fn(f32) -> Spot) { for i in 1..=8 { self.to(place(i as f32 / 8.)); } }
}
impl OutlineBuilder for Lines {
    fn move_to(&mut self, x: f32, y: f32) { self.close(); (self.at, self.from) = (moved(&self.of, [x, y]), moved(&self.of, [x, y])); }
    fn line_to(&mut self, x: f32, y: f32) { self.to(moved(&self.of, [x, y])); }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.at, moved(&self.of, [x1, y1]), moved(&self.of, [x, y]));
        self.bend(|t| std::array::from_fn(|i| { let s = 1. - t; s * s * a[i] + 2. * s * t * b[i] + t * t * c[i] }));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.at, moved(&self.of, [x1, y1]), moved(&self.of, [x2, y2]), moved(&self.of, [x, y]));
        self.bend(|t| std::array::from_fn(|i| { let s = 1. - t; s * s * s * a[i] + 3. * s * s * t * b[i] + 3. * s * t * t * c[i] + t * t * t * d[i] }));
    }
    fn close(&mut self) { if self.at != self.from { let p = self.from; self.to(p); } }
}

/// The colours along a gradient, in their order.
struct Stops { all: Vec<(f32, [f32; 4])>, extend: GradientExtend }
impl Stops {
    fn new(stops: GradientStopsIter, extend: GradientExtend) -> Self {
        let mut all: Vec<_> = stops.map(|s| (s.stop_offset, covered([s.color.red, s.color.green, s.color.blue, s.color.alpha]))).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self { all, extend }
    }
    fn at(&self, t: f32) -> [f32; 4] {
        let (Some(first), Some(last)) = (self.all.first(), self.all.last()) else { return [0.; 4] };
        let long = last.0 - first.0;
        let t = if long <= 0. { t } else {
            let turns = (t - first.0) / long;
            match self.extend {
                GradientExtend::Pad => t,
                GradientExtend::Repeat => first.0 + turns.rem_euclid(1.) * long,
                GradientExtend::Reflect => { let m = turns.rem_euclid(2.); first.0 + if m > 1. { 2. - m } else { m } * long }
            }
        };
        if t <= first.0 { return first.1; }
        for pair in self.all.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if t <= b.0 { let m = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 1. }; return std::array::from_fn(|i| a.1[i] + (b.1[i] - a.1[i]) * m); }
        }
        last.1
    }
}

impl<'a> Painter<'a> for Easel<'_> {
    fn outline_glyph(&mut self, glyph: GlyphId) {
        let mut lines = Lines { of: self.now(), from: [0.; 2], at: [0.; 2], all: vec![] };
        self.face.outline_glyph(glyph, &mut lines);
        lines.close();
        self.outline = self.fill(&lines.all);
    }
    fn paint(&mut self, paint: Paint<'a>) {
        let Some(to_font) = back(&self.now()) else { return };
        let color: Box<dyn Fn(Spot) -> [f32; 4]> = match paint {
            Paint::Solid(c) => { let c = covered([c.red, c.green, c.blue, c.alpha]); Box::new(move |_| c) }
            Paint::LinearGradient(g) => {
                let stops = Stops::new(g.stops(0, &[]), g.extend);
                // The third point turns the gradient: only what stands square to it counts.
                let (dx, dy, px, py) = (g.x1 - g.x0, g.y1 - g.y0, g.y2 - g.y0, g.x0 - g.x2);
                let long = px * px + py * py;
                let (ex, ey) = if long > 0. { let m = (dx * px + dy * py) / long; (px * m, py * m) } else { (dx, dy) };
                let all = ex * ex + ey * ey;
                Box::new(move |[x, y]| stops.at(if all > 0. { ((x - g.x0) * ex + (y - g.y0) * ey) / all } else { 1. }))
            }
            Paint::RadialGradient(g) => {
                let stops = Stops::new(g.stops(0, &[]), g.extend);
                let (cx, cy, cr) = (g.x1 - g.x0, g.y1 - g.y0, g.r1 - g.r0);
                let a = cx * cx + cy * cy - cr * cr;
                Box::new(move |[x, y]| {
                    let (px, py) = (x - g.x0, y - g.y0);
                    let (b, c) = (px * cx + py * cy + g.r0 * cr, px * px + py * py - g.r0 * g.r0);
                    let ways = if a.abs() < 1e-6 { [if b == 0. { f32::NAN } else { c / (2. * b) }; 2] } else { let d = (b * b - a * c).sqrt(); let (p, q) = ((b + d) / a, (b - d) / a); [p.max(q), p.min(q)] };
                    ways.into_iter().find(|t| t.is_finite() && g.r0 + t * cr >= 0.).map_or([0.; 4], |t| stops.at(t))
                })
            }
            Paint::SweepGradient(g) => {
                let stops = Stops::new(g.stops(0, &[]), g.extend);
                let (from, all) = (g.start_angle * 180., (g.end_angle - g.start_angle) * 180.);
                Box::new(move |[x, y]| stops.at(if all == 0. { 1. } else { ((y - g.center_y).atan2(x - g.center_x).to_degrees().rem_euclid(360.) - from) / all }))
            }
        };
        let (n, mask) = (self.px, self.clips.last().unwrap_or(&self.outline));
        let Some((_, sheet)) = self.sheets.last_mut() else { return };
        for (i, (dot, part)) in sheet.iter_mut().zip(mask).enumerate() {
            if *part <= 0. { continue; }
            let c = color(moved(&to_font, [(i % n) as f32 + 0.5, (i / n) as f32 + 0.5])).map(|c| c * part);
            *dot = std::array::from_fn(|k| c[k] + dot[k] * (1. - c[3]));
        }
    }
    fn push_clip(&mut self) { let mask = self.outline.clone(); self.clip(mask); }
    fn push_clip_box(&mut self, b: ClipBox) {
        let p = [[b.x_min, b.y_min], [b.x_max, b.y_min], [b.x_max, b.y_max], [b.x_min, b.y_max]].map(|p| moved(&self.now(), p));
        let mask = self.fill(&[(p[0], p[1]), (p[1], p[2]), (p[2], p[3]), (p[3], p[0])]);
        self.clip(mask);
    }
    fn pop_clip(&mut self) { self.clips.pop(); }
    fn push_layer(&mut self, mode: CompositeMode) { self.sheets.push((mode, vec![[0.; 4]; self.px * self.px])); }
    fn pop_layer(&mut self) {
        if self.sheets.len() < 2 { return; }
        let Some((mode, above)) = self.sheets.pop() else { return };
        let Some((_, below)) = self.sheets.last_mut() else { return };
        for (d, s) in below.iter_mut().zip(above) { *d = mixed(mode, s, *d); }
    }
    fn push_transform(&mut self, t: Transform) { let now = after(&self.now(), &t); self.moves.push(now); }
    fn pop_transform(&mut self) { if self.moves.len() > 1 { self.moves.pop(); } }
}
/// One dot over another, in the way the font asks for.
fn mixed(mode: CompositeMode, s: [f32; 4], d: [f32; 4]) -> [f32; 4] {
    use CompositeMode::*;
    let (sa, da) = (s[3], d[3]);
    let parts = |fs: f32, fd: f32| std::array::from_fn(|i| (s[i] * fs + d[i] * fd).clamp(0., 1.));
    let blend = |f: &dyn Fn(f32, f32) -> f32| std::array::from_fn(|i| if i == 3 { sa + da - sa * da } else {
        if sa <= 0. || da <= 0. { s[i] + d[i] } else { (s[i] * (1. - da) + d[i] * (1. - sa) + sa * da * f(s[i] / sa, d[i] / da)).clamp(0., 1.) }
    });
    let hard = |s: f32, d: f32| if s <= 0.5 { 2. * s * d } else { 1. - 2. * (1. - s) * (1. - d) };
    match mode {
        Clear => [0.; 4], Source => s, Destination => d,
        DestinationOver => parts(1. - da, 1.), SourceIn => parts(da, 0.), DestinationIn => parts(0., sa), SourceOut => parts(1. - da, 0.), DestinationOut => parts(0., 1. - sa),
        SourceAtop => parts(da, 1. - sa), DestinationAtop => parts(1. - da, sa), Xor => parts(1. - da, 1. - sa), Plus => parts(1., 1.),
        Screen => blend(&|s, d| s + d - s * d), Multiply => blend(&|s, d| s * d), Darken => blend(&f32::min), Lighten => blend(&f32::max),
        HardLight => blend(&hard), Overlay => blend(&|s, d| hard(d, s)), SoftLight => blend(&|s, d| (1. - 2. * s) * d * d + 2. * s * d),
        Difference => blend(&|s, d| (s - d).abs()), Exclusion => blend(&|s, d| s + d - 2. * s * d),
        ColorDodge => blend(&|s, d| if s >= 1. { 1. } else { (d / (1. - s)).min(1.) }), ColorBurn => blend(&|s, d| if s <= 0. { 0. } else { 1. - ((1. - d) / s).min(1.) }),
        SourceOver | Hue | Saturation | Color | Luminosity => parts(1., 1. - sa),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_that_belong_together_are_one_emoji() {
        let n = |s: &str| together(&s.chars().collect::<Vec<_>>());
        assert_eq!(n("🏔\u{fe0f} high"), Some(2));
        assert_eq!(n("👍🏽!"), Some(2));
        assert_eq!(n("👨\u{200d}👩\u{200d}👧 home"), Some(5));
        assert_eq!(n("🇮🇳🇫🇷"), Some(2));
        assert_eq!(n("1\u{fe0f}\u{20e3}"), Some(3));
        assert_eq!(n("✅ done"), Some(1));
        for plain in ["1. one", "a", "→ next", "✓", "₹45", "हाँ", "#1", "☀ sun", "• x", ""] { assert_eq!(n(plain), None, "{plain}"); }
    }

    #[test]
    fn the_empty_letters_take_room_and_leave_no_box() {
        let ctx = egui::Context::default();
        super::super::letters::dress(&ctx, None);
        let _ = ctx.run(Default::default(), |_| {});
        let c = char::from_u32(FIRST + 7).unwrap();
        for font in [super::super::letters::medium(14.5), super::super::letters::regular(13.), super::super::letters::bold(18.)] {
            assert!(ctx.fonts(|f| f.has_glyph(&font, c)));
            let g = ctx.fonts(|f| f.layout_no_wrap(c.to_string(), font.clone(), Color32::WHITE));
            let one = &g.rows[0].glyphs[0];
            assert!((one.advance_width - font.size * WIDE).abs() < 0.6, "{} at {}", one.advance_width, font.size);
            assert!(one.uv_rect.is_nothing());
        }
        // A text without any is left alone, and so is one that nobody knows.
        assert_eq!(mark("K2: 8,611 m ₹45"), "K2: 8,611 m ₹45");
        assert_eq!(plain("✓ done"), "✓ done");
    }

    #[test]
    fn a_picture_gets_smaller_without_losing_its_colour() {
        let dots: Vec<[f32; 4]> = (0..136 * 128).map(|_| [0.5, 0.25, 0., 1.]).collect();
        let small = smaller(&dots, 136, 128, 34);
        assert_eq!(small.len(), 34 * 34);
        assert_eq!(small[17 * 34 + 17], [128, 64, 0, 255]);
        // It is wider than high: a little of the upper edge stays empty.
        assert!(small[17][3] < 255 && small[17 * 34][3] == 255);
    }

    /// With `OPENFALL_EMOJI` as the font and `OPENFALL_LOOK` as the folder: one sheet with many of them.
    #[test]
    fn emojis_of_a_real_font() {
        let (Some(dir), Some(_)) = (std::env::var_os("OPENFALL_LOOK").map(std::path::PathBuf::from), std::env::var_os("OPENFALL_EMOJI")) else { return };
        let bytes = font().unwrap();
        let face = Face::parse(&bytes, 0).unwrap();
        let all = ["🏔️", "😊", "🎉", "👍", "👍🏽", "❤️", "✅", "⭐", "🇮🇳", "👨‍👩‍👧", "1️⃣", "☀️", "🚀", "🍕", "🐶", "📁", "🎵", "🌙", "⚠️", "💡"];
        let (px, big) = (40, 120);
        let (wide, high) = (all.len() * big, big + px);
        let mut out = vec![[12u8, 12, 11]; wide * high];
        for (i, said) in all.iter().enumerate() {
            let began = std::time::Instant::now();
            let Some(glyph) = sign(&face, said) else { println!("{said}: not in the font"); continue };
            for (px, top) in [(big, 0), (px, big)] {
                let dots = draw(&face, glyph, px).unwrap();
                for (n, d) in dots.iter().enumerate() {
                    let to = &mut out[(top + n / px) * wide + i * big + n % px];
                    *to = std::array::from_fn(|c| (d[c] as f32 + to[c] as f32 * (1. - d[3] as f32 / 255.)) as u8);
                }
            }
            println!("{said}: {:.1} ms", began.elapsed().as_secs_f64() * 1e3);
        }
        let mut file = format!("P6 {wide} {high} 255\n").into_bytes();
        file.extend(out.into_iter().flatten());
        std::fs::write(dir.join("emojis.ppm"), file).unwrap();
    }
}
