//! Screenshots for apps that expose little or no accessibility data.
//!
//! A `Shot` is what the model saw: a JPEG, its pixel size and the window's
//! rectangle in screen points, so a point on the image maps back to the screen.
//! A `Thumb` is a small grayscale copy used to tell whether the screen changed:
//! before a coordinate click (is the target still where the model saw it?) and
//! after it (did anything happen?).

#[derive(Clone, Debug, Default)]
pub struct Thumb {
    pub w: usize,
    pub h: usize,
    /// Row-major grayscale, top row first.
    pub px: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Shot {
    pub jpeg: Vec<u8>,
    /// Pixel size of `jpeg`, the coordinates the model answers in.
    pub size: (u32, u32),
    /// Window rectangle in global top-left points: x, y, w, h.
    pub rect: [f64; 4],
    pub thumb: Thumb,
    /// The picture as it was taken, only to compare it with the next one: this is never sent or saved.
    pub whole: Option<std::sync::Arc<Rgb>>,
    pub taken: Option<std::time::Instant>,
}

impl Shot {
    /// Map a point on the image to global screen points. None when outside the image.
    pub fn to_screen(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (w, h) = (self.size.0 as f64, self.size.1 as f64);
        if w < 1. || h < 1. || !(0. ..w).contains(&x) || !(0. ..h).contains(&y) {
            return None;
        }
        Some((self.rect[0] + (x + 0.5) * self.rect[2] / w, self.rect[1] + (y + 0.5) * self.rect[3] / h))
    }
    /// The same point as a fraction of the window, for comparing thumbnails.
    pub fn fraction(&self, x: f64, y: f64) -> (f64, f64) {
        (x / self.size.0.max(1) as f64, y / self.size.1.max(1) as f64)
    }
    pub fn data_url(&self) -> String {
        format!("data:image/jpeg;base64,{}", base64(&self.jpeg))
    }
}

impl Rgb {
    /// Read an uncompressed 24- or 32-bit BMP (what `sips -s format bmp` writes).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn from_bmp(b: &[u8]) -> Option<Rgb> {
        let u32_at = |i: usize| b.get(i..i + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
        let i32_at = |i: usize| u32_at(i).map(|v| v as i32);
        if b.get(0..2)? != b"BM" {
            return None;
        }
        let offset = u32_at(10)? as usize;
        let w = i32_at(18)?;
        let h = i32_at(22)?;
        let bpp = u16::from_le_bytes([*b.get(28)?, *b.get(29)?]) as usize;
        let compression = u32_at(30)?;
        if w <= 0 || h == 0 || w > 4096 || h.unsigned_abs() > 4096 || !(bpp == 24 || bpp == 32) || !(compression == 0 || compression == 3) {
            return None;
        }
        let (w, top_down, h) = (w as usize, h < 0, h.unsigned_abs() as usize);
        let bytes = bpp / 8;
        let stride = (w * bytes).div_ceil(4) * 4;
        let mut px = Vec::with_capacity(w * h * 3);
        for row in 0..h {
            let src = if top_down { row } else { h - 1 - row };
            let start = offset + src * stride;
            let line = b.get(start..start + w * bytes)?;
            for p in line.chunks_exact(bytes) {
                px.extend([p[2], p[1], p[0]]);
            }
        }
        Some(Rgb { w, h, px })
    }
}

impl Thumb {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn from_bmp(b: &[u8]) -> Option<Thumb> {
        Some(Rgb::from_bmp(b)?.grayscale())
    }

    /// Did a line appear from `a` to `b` (as fractions)? Something changed nearly everywhere on that way.
    pub fn drawn(&self, other: &Thumb, a: (f64, f64), b: (f64, f64)) -> bool {
        const STOPS: usize = 12;
        let hit = |i: usize| { let t = i as f64 / STOPS as f64; self.diff(other, Some(((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t), 0.004))) > 0. };
        (a.0 - b.0).hypot(a.1 - b.1) > 0.02 && (1..STOPS).filter(|&i| hit(i)).count() >= 8
    }

    /// Share of pixels that differ noticeably, over the whole image or a box
    /// of `radius` (fraction of the width) around a point given as fractions.
    /// Images of different sizes count as fully changed.
    pub fn diff(&self, other: &Thumb, around: Option<((f64, f64), f64)>) -> f64 {
        if self.w != other.w || self.h != other.h || self.px.is_empty() {
            return 1.;
        }
        let (x0, y0, x1, y1) = match around {
            Some(((fx, fy), r)) => {
                let r = ((r * self.w as f64).round() as isize).max(1);
                let cx = (fx * self.w as f64) as isize;
                let cy = (fy * self.h as f64) as isize;
                let clamp = |v: isize, hi: usize| v.clamp(0, hi as isize) as usize;
                (clamp(cx - r, self.w), clamp(cy - r, self.h), clamp(cx + r + 1, self.w), clamp(cy + r + 1, self.h))
            }
            None => (0, 0, self.w, self.h),
        };
        let (mut changed, mut total) = (0usize, 0usize);
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y * self.w + x;
                total += 1;
                if self.px[i].abs_diff(other.px[i]) > 24 {
                    changed += 1;
                }
            }
        }
        if total == 0 {
            1.
        } else {
            changed as f64 / total as f64
        }
    }
    /// Is this spot, as large as what a finger covers, just as it was? Only where something can be recognised on it:
    /// a plain area looks the same when something else lies there.
    pub fn same_spot(&self, now: &Thumb, (fx, fy): (f64, f64)) -> bool {
        if (self.w, self.h) != (now.w, now.h) || self.px.is_empty() { return false; }
        let (r, w, h) = ((self.w as isize / 100).max(2), self.w as isize, self.h as isize);
        let (cx, cy) = ((fx * self.w as f64) as isize, (fy * self.h as f64) as isize);
        if cx < r || cy < r || cx + r >= w || cy + r >= h { return false; }
        let spot = || (cy - r..=cy + r).flat_map(|y| (cx - r..=cx + r).map(move |x| (y * w + x) as usize));
        let (low, high) = spot().map(|i| self.px[i]).fold((255u8, 0u8), |(a, b), p| (a.min(p), b.max(p)));
        high - low >= 40 && spot().all(|i| self.px[i].abs_diff(now.px[i]) <= 12)
    }
    /// Do both show the very same? Finer than `diff`: one letter that changed counts, noise does not.
    pub fn like(&self, other: &Thumb) -> bool {
        (self.w, self.h) == (other.w, other.h) && !self.px.is_empty() && self.px.iter().zip(&other.px).all(|(a, b)| a.abs_diff(*b) <= 3)
    }
    /// The same for all that lies around a part of it, given as fractions: left, top, right, bottom.
    pub fn like_around(&self, other: &Thumb, [x0, y0, x1, y1]: [f64; 4]) -> bool {
        let at = |v: f64, all: usize| (v * all as f64).round().clamp(0., all as f64) as usize;
        let (x0, y0, x1, y1) = (at(x0, self.w), at(y0, self.h), at(x1, self.w), at(y1, self.h));
        let part = |t: &Thumb| Thumb { w: t.px.len(), h: 1, px: t.px.iter().enumerate().filter(|(i, _)| { let (x, y) = (i % t.w, i / t.w); x < x0 || x >= x1 || y < y0 || y >= y1 }).map(|(_, p)| *p).collect() };
        (self.w, self.h) == (other.w, other.h) && part(self).like(&part(other))
    }
    /// Where the spot around this point of `self` is in `now`, when it only moved a little: a list that
    /// got one more row, a page that was scrolled. None when it is nowhere near, or in two places.
    pub fn follow(&self, now: &Thumb, (fx, fy): (f64, f64)) -> Option<(f64, f64)> {
        if self.w != now.w || self.h != now.h || self.px.is_empty() { return None; }
        // Wider than high, as words are.
        let (w, h, a, b) = (self.w as isize, self.h as isize, (self.w as isize / 25).max(3), (self.w as isize / 50).max(3));
        if w <= 2 * a || h <= 2 * b { return None; }
        let (cx, cy) = (((fx * self.w as f64) as isize).clamp(a, w - a - 1), ((fy * self.h as f64) as isize).clamp(b, h - b - 1));
        let spot: Vec<i32> = (-b..=b).flat_map(|y| (-a..=a).map(move |x| (x, y))).map(|(x, y)| i32::from(self.px[((cy + y) * w + cx + x) as usize])).collect();
        let (all, wide) = (spot.len() as i32, 2 * a as usize + 1);
        // A plain area looks the same everywhere.
        let mean = spot.iter().sum::<i32>() / all;
        if spot.iter().map(|p| (p - mean).abs()).sum::<i32>() < 6 * all { return None; }
        let most = 5 * all;
        let off = |x: isize, y: isize| {
            let mut sum = 0;
            for (row, want) in spot.chunks_exact(wide).enumerate() {
                let from = ((y - b + row as isize) * w + x - a) as usize;
                sum += now.px[from..from + wide].iter().zip(want).map(|(p, q)| (i32::from(*p) - q).abs()).sum::<i32>();
                if sum > 2 * most { return None; }
            }
            Some(sum)
        };
        let mut hits: Vec<(i32, isize, isize)> = vec![];
        for y in (cy - h / 3).max(b)..=(cy + h / 3).min(h - b - 1) {
            for x in (cx - w / 8).max(a)..=(cx + w / 8).min(w - a - 1) { hits.extend(off(x, y).map(|sum| (sum, x, y))); }
        }
        let (sum, x, y) = *hits.iter().min()?;
        // Another place that is about as good: nobody can tell which one it is.
        if sum > most || hits.iter().any(|(s, i, j)| *s <= most.max(2 * sum) && ((i - x).abs() > a / 3 || (j - y).abs() > b / 2)) { return None; }
        Some((fx + (x - cx) as f64 / self.w as f64, fy + (y - cy) as f64 / self.h as f64))
    }
}

/// RGB pixels, row-major, top row first.
#[derive(Clone, Debug, Default)]
pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}
#[cfg(any(test, windows, target_os = "linux"))]
pub fn frame_len(w: i32, h: i32) -> Result<usize, String> {
    if !(2..=16384).contains(&w) || !(2..=16384).contains(&h) || w * h > 64 * 1024 * 1024 {
        return Err("Unsupported window dimensions".into());
    }
    Ok((w * h * 4) as usize)
}

impl Rgb {
    /// From 32-bit BGRA/BGRX rows (Windows DIBs).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn from_bgra(w: usize, h: usize, data: &[u8]) -> Option<Rgb> {
        let line = data.get(..w * h * 4)?;
        let px = line.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        Some(Rgb { w, h, px })
    }
    /// The same with its longer side at most `most`.
    #[cfg(any(test, target_os = "android"))]
    pub fn smaller(&self, most: usize) -> Rgb {
        let k = self.w.max(self.h) as f64 / most.max(1) as f64;
        if k <= 1. { return self.clone(); }
        let (w, h) = (((self.w as f64 / k) as usize).max(1), ((self.h as f64 / k) as usize).max(1));
        let px = (0..w * h).flat_map(|i| { let at = (i / w * self.h / h * self.w + i % w * self.w / w) * 3; [self.px[at], self.px[at + 1], self.px[at + 2]] }).collect();
        Rgb { w, h, px }
    }
    #[cfg(any(test, target_os = "android"))]
    pub fn from_jpeg(data: &[u8]) -> Option<Rgb> {
        let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(data));
        let px = decoder.decode().ok()?;
        let (w, h) = decoder.dimensions()?;
        (w > 0 && h > 0 && px.len() == w.checked_mul(h)?.checked_mul(3)?).then_some(Rgb { w, h, px })
    }
    /// One part (left, top, width, height) of 32-bit BGRA rows, its longer side at most `most`: cut out
    /// and made smaller in one go, for what is looked at many times a second.
    #[cfg(any(test, windows, target_os = "linux"))]
    pub fn from_bgra_part(w: usize, h: usize, data: &[u8], part: [f64; 4], most: usize) -> Option<Rgb> {
        let data = data.get(..w * h * 4)?;
        let within = |v: f64, end: usize| v.round().clamp(0., end as f64) as usize;
        let (left, top) = (within(part[0], w), within(part[1], h));
        let (cw, ch) = (within(part[0] + part[2], w).checked_sub(left)?, within(part[1] + part[3], h).checked_sub(top)?);
        if cw == 0 || ch == 0 { return None; }
        let scale = (cw.max(ch) as f64 / most.max(1) as f64).max(1.);
        let (tw, th) = (((cw as f64 / scale).round() as usize).max(1), ((ch as f64 / scale).round() as usize).max(1));
        let span = |i: usize, from: usize, to: usize| (i * from / to, ((i + 1) * from / to).max(i * from / to + 1));
        let columns: Vec<(usize, usize)> = (0..tw).map(|i| span(i, cw, tw)).collect();
        let mut px = Vec::with_capacity(tw * th * 3);
        let mut sums = vec![[0u32; 3]; tw];
        for (y0, y1) in (0..th).map(|i| span(i, ch, th)) {
            sums.fill([0; 3]);
            for y in top + y0..top + y1 {
                let row = &data[(y * w + left) * 4..(y * w + left + cw) * 4];
                for (sum, (x0, x1)) in sums.iter_mut().zip(&columns) {
                    for p in row[x0 * 4..x1 * 4].chunks_exact(4) {
                        for c in 0..3 { sum[c] += u32::from(p[2 - c]); }
                    }
                }
            }
            for (sum, (x0, x1)) in sums.iter().zip(&columns) {
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                px.extend(sum.map(|v| (v / n) as u8));
            }
        }
        Some(Rgb { w: tw, h: th, px })
    }
    /// From a binary PPM (P6, maxval 255).
    #[cfg(test)]
    pub fn from_ppm(b: &[u8]) -> Option<Rgb> {
        let mut fields = vec![];
        let mut i = 0;
        while fields.len() < 4 {
            while b.get(i)?.is_ascii_whitespace() {
                i += 1;
            }
            if b[i] == b'#' {
                while *b.get(i)? != b'\n' {
                    i += 1;
                }
                continue;
            }
            let start = i;
            while !b.get(i)?.is_ascii_whitespace() {
                i += 1;
            }
            fields.push(std::str::from_utf8(&b[start..i]).ok()?.to_owned());
        }
        let (w, h): (usize, usize) = (fields[1].parse().ok()?, fields[2].parse().ok()?);
        if fields[0] != "P6" || fields[3] != "255" || w == 0 || h == 0 || w > 16384 || h > 16384 {
            return None;
        }
        let px = b.get(i + 1..i + 1 + w * h * 3)?.to_vec();
        Some(Rgb { w, h, px })
    }
    /// One part of it: left, top, width and height as shares of the whole.
    pub fn part(&self, part: [f64; 4]) -> Rgb {
        let at = |v: f64, all: usize| ((v * all as f64).round().max(0.) as usize).min(all);
        let (x, y) = (at(part[0], self.w), at(part[1], self.h));
        let (w, h) = (at(part[0] + part[2], self.w) - x, at(part[1] + part[3], self.h) - y);
        let px = (y..y + h).flat_map(|r| self.px[(r * self.w + x) * 3..(r * self.w + x + w) * 3].iter().copied()).collect();
        Rgb { w, h, px }
    }
    /// Another picture beneath this one, as wide as this one.
    pub fn over(&self, below: &Rgb) -> Rgb {
        let (w, gap) = (self.w, 8);
        let h = below.h * w / below.w.max(1);
        let mut px = self.px.clone();
        px.resize(px.len() + gap * w * 3, 255);
        for y in 0..h {
            let line = y * below.h / h;
            for x in 0..w { let i = (line * below.w + x * below.w / w) * 3; px.extend_from_slice(&below.px[i..i + 3]); }
        }
        Rgb { w, h: self.h + gap + h, px }
    }
    /// Area-average downscale so the longer side is at most `max`.
    pub fn fit(&self, max: usize) -> Rgb {
        let scale = (self.w.max(self.h) as f64 / max as f64).max(1.);
        let (tw, th) = (((self.w as f64 / scale).round() as usize).max(1), ((self.h as f64 / scale).round() as usize).max(1));
        if (tw, th) == (self.w, self.h) {
            return self.clone();
        }
        let mut px = Vec::with_capacity(tw * th * 3);
        for ty in 0..th {
            let (y0, y1) = (ty * self.h / th, ((ty + 1) * self.h / th).max(ty * self.h / th + 1));
            for tx in 0..tw {
                let (x0, x1) = (tx * self.w / tw, ((tx + 1) * self.w / tw).max(tx * self.w / tw + 1));
                let mut sum = [0u32; 3];
                for y in y0..y1 {
                    for x in x0..x1 {
                        let i = (y * self.w + x) * 3;
                        for c in 0..3 {
                            sum[c] += self.px[i + c] as u32;
                        }
                    }
                }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                px.extend(sum.map(|v| (v / n) as u8));
            }
        }
        Rgb { w: tw, h: th, px }
    }
    /// Sharp enough to tell one row of a list from the next.
    pub fn thumb(&self) -> Thumb {
        self.fit(400).grayscale()
    }
    fn grayscale(&self) -> Thumb {
        let px = self.px.chunks_exact(3).map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8).collect();
        Thumb { w: self.w, h: self.h, px }
    }
    /// The shot for the model and for change checks. `rect` is the window in
    /// the same units the adapter's clicks use.
    pub fn shot(self, rect: [f64; 4], full: bool) -> Result<Shot, String> {
        let mut shot = Shot { rect, thumb: self.thumb(), taken: Some(std::time::Instant::now()), ..Default::default() };
        if full {
            let img = self.fit(1280);
            let mut out = vec![];
            jpeg_encoder::Encoder::new(&mut out, 70)
                .encode(&img.px, img.w as u16, img.h as u16, jpeg_encoder::ColorType::Rgb)
                .map_err(|e| format!("Could not encode the screenshot: {e}"))?;
            shot.size = (img.w as u32, img.h as u32);
            shot.jpeg = out;
        }
        shot.whole = Some(self.into());
        Ok(shot)
    }
}

/// Password fields from the last accessibility read. Missing bounds prevent a full capture.
#[derive(Default)]
pub struct SecureFields {
    window: Option<[f64; 4]>,
    rects: Vec<[f64; 4]>,
    missing: bool,
}

impl SecureFields {
    pub fn at(window: Option<[f64; 4]>) -> Self {
        Self { window, ..Default::default() }
    }

    /// Is there one at all?
    pub fn any(&self) -> bool { self.missing || !self.rects.is_empty() }

    pub fn record(&mut self, rect: Option<[f64; 4]>) {
        if let Some(r) = rect.filter(|r| r.iter().all(|v| v.is_finite()) && r[2] > 0. && r[3] > 0.) {
            self.rects.push(r);
        } else {
            self.missing = true;
        }
    }

    pub fn rects(&self, window: [f64; 4]) -> Result<&[[f64; 4]], String> {
        if self.window != Some(window) {
            return Err("Window geometry changed. Observe again before capturing.".into());
        }
        if self.missing {
            return Err("Cannot locate a password field to hide it in the screenshot.".into());
        }
        Ok(&self.rects)
    }
}

/// Round outwards and pad by two image pixels on every edge.
pub fn mask(img: &mut Rgb, window: [f64; 4], rects: &[[f64; 4]]) {
    let [left, top, width, height] = window;
    let (sx, sy) = (img.w as f64 / width, img.h as f64 / height);
    for &[x, y, w, h] in rects {
        let x0 = (((x - left) * sx).floor() - 2.) as usize;
        let y0 = (((y - top) * sy).floor() - 2.) as usize;
        let x1 = ((((x - left + w) * sx).ceil() + 2.) as usize).min(img.w);
        let y1 = ((((y - top + h) * sy).ceil() + 2.) as usize).min(img.h);
        if x0 >= x1 {
            continue;
        }
        for row in y0..y1 {
            img.px[(row * img.w + x0) * 3..(row * img.w + x1) * 3].fill(0);
        }
    }
}

/// Width and height from a JPEG's frame header.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.get(0..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = b[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        // SOF0..SOF15 except DHT (C4), JPG (C8) and DAC (CC).
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let h = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
            let w = u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32;
            return Some((w, h));
        }
        i += 2 + len;
    }
    None
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The way in one go gives the very pixels that cutting out and making smaller one after the other do.
    #[test]
    fn a_part_of_a_picture_in_one_go() {
        let (w, h) = (97, 61);
        let bgra: Vec<u8> = (0..w * h).flat_map(|i| [(i * 7 % 251) as u8, (i / w * 4) as u8, (i % w * 2) as u8, 9]).collect();
        let whole = Rgb::from_bgra(w, h, &bgra).unwrap();
        let same = |a: &Rgb, b: &Rgb| (a.w, a.h) == (b.w, b.h) && a.px == b.px;
        for most in [400, 97, 40, 7] {
            assert!(same(&Rgb::from_bgra_part(w, h, &bgra, [0., 0., w as f64, h as f64], most).unwrap(), &whole.fit(most)), "{most}");
            let cut = Rgb { w: 50, h: 30, px: (10..40).flat_map(|y| whole.px[(y * w + 20) * 3..(y * w + 70) * 3].to_vec()).collect() };
            assert!(same(&Rgb::from_bgra_part(w, h, &bgra, [20.2, 9.8, 50., 30.], most).unwrap(), &cut.fit(most)), "{most}");
        }
        // What hangs out of the window is left out. Nothing at all, or too few bytes, is no picture.
        let edge = Rgb::from_bgra_part(w, h, &bgra, [-5., 50., 25., 40.], 400).unwrap();
        assert_eq!((edge.w, edge.h), (20, 11));
        assert!(Rgb::from_bgra_part(w, h, &bgra, [200., 0., 10., 10.], 400).is_none());
        assert!(Rgb::from_bgra_part(w, h, &bgra[..100], [0., 0., 10., 10.], 400).is_none());
    }

    fn check_mask(rect: [f64; 4], xs: std::ops::Range<usize>, ys: std::ops::Range<usize>) {
        let mut img = Rgb { w: 20, h: 12, px: vec![255; 20 * 12 * 3] };
        mask(&mut img, [-10., 50., 10., 24.], &[rect]);
        for (i, pixel) in img.px.chunks_exact(3).enumerate() {
            let inside = xs.contains(&(i % img.w)) && ys.contains(&(i / img.w));
            assert_eq!(pixel, if inside { [0; 3] } else { [255; 3] });
        }
    }

    #[test]
    fn mask_scales_and_pads() {
        check_mask([-7.25, 57., 2., 4.], 3..12, 1..8);
    }

    #[test]
    fn mask_clips_partial_rect() {
        check_mask([-12., 68., 5., 10.], 0..8, 7..12);
    }

    #[test]
    fn mask_ignores_distant_rect() {
        check_mask([5., 52., 3., 10.], 0..0, 0..0);
    }

    #[test]
    fn missing_password_bounds_block_capture() {
        let mut fields = SecureFields::at(Some([0.; 4]));
        fields.record(None);
        fields.record(Some([1., 2., 3., 4.]));
        assert!(fields.rects([0.; 4]).is_err());
    }

    fn bmp(w: usize, h: usize, top_down: bool, fill: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        let stride = (w * 3).div_ceil(4) * 4;
        let mut b = vec![0u8; 54 + stride * h];
        b[0..2].copy_from_slice(b"BM");
        b[10..14].copy_from_slice(&54u32.to_le_bytes());
        b[14..18].copy_from_slice(&40u32.to_le_bytes());
        b[18..22].copy_from_slice(&(w as i32).to_le_bytes());
        b[22..26].copy_from_slice(&(if top_down { -(h as i32) } else { h as i32 }).to_le_bytes());
        b[28..30].copy_from_slice(&24u16.to_le_bytes());
        for y in 0..h {
            let row = if top_down { y } else { h - 1 - y };
            for x in 0..w {
                let [r, g, bl] = fill(x, y);
                let i = 54 + row * stride + x * 3;
                b[i..i + 3].copy_from_slice(&[bl, g, r]);
            }
        }
        b
    }

    #[test]
    fn reads_bmp_both_orientations() {
        for top_down in [true, false] {
            let rgb = Rgb::from_bmp(&bmp(5, 3, top_down, |x, y| [x as u8, y as u8, 42])).unwrap();
            assert_eq!(&rgb.px[33..36], &[1, 2, 42]);
            let t = Thumb::from_bmp(&bmp(5, 3, top_down, |x, y| if x == 1 && y == 0 { [255, 255, 255] } else { [0, 0, 0] })).unwrap();
            assert_eq!((t.w, t.h), (5, 3));
            assert!(t.px[1] > 250, "top row first");
            assert_eq!(t.px.iter().filter(|p| **p > 0).count(), 1);
        }
        assert!(Thumb::from_bmp(b"nope").is_none());
    }

    #[test]
    fn diff_whole_and_around_a_point() {
        let a = Thumb::from_bmp(&bmp(100, 50, true, |_, _| [10, 10, 10])).unwrap();
        // A change in the top-left corner only.
        let b = Thumb::from_bmp(&bmp(100, 50, true, |x, y| if x < 10 && y < 10 { [200, 200, 200] } else { [10, 10, 10] })).unwrap();
        assert_eq!(a.diff(&a, None), 0.);
        assert!((a.diff(&b, None) - 0.02).abs() < 1e-9);
        assert!(a.diff(&b, Some(((0.05, 0.1), 0.03))) > 0.9, "the target area changed");
        assert_eq!(a.diff(&b, Some(((0.8, 0.8), 0.03))), 0., "far away is unchanged");
        let small = Thumb::from_bmp(&bmp(10, 10, true, |_, _| [0, 0, 0])).unwrap();
        assert_eq!(a.diff(&small, None), 1.);
        let plain = Thumb { w: 200, h: 100, px: vec![250; 20000] };
        let mut line = plain.clone();
        for x in 40..80 { line.px[50 * 200 + x] = 40; }
        assert!(plain.diff(&line, None) <= 0.002 && plain.drawn(&line, (0.2, 0.5), (0.4, 0.5)));
        assert!(!plain.drawn(&line, (0.2, 0.2), (0.4, 0.9)) && !plain.drawn(&plain, (0.2, 0.5), (0.4, 0.5)));
    }

    #[test]
    fn maps_image_pixels_to_screen_points() {
        let s = Shot { size: (1280, 800), rect: [100., 50., 1600., 1000.], ..Default::default() };
        let (x, y) = s.to_screen(640., 400.).unwrap();
        assert!((x - 900.625).abs() < 1e-9 && (y - 550.625).abs() < 1e-9);
        assert!(s.to_screen(1280., 10.).is_none());
        assert!(s.to_screen(-1., 10.).is_none());
    }

    #[test]
    fn isolated_frame_limits() {
        assert_eq!(frame_len(1920, 1080).unwrap(), 8294400);
        for (w, h) in [(0, 5), (2, -1), (i32::MAX, 10), (16384, 16384)] {
            assert!(frame_len(w, h).is_err());
        }
        assert!(Rgb::from_bgra(2, 2, &[0; 15]).is_none());
    }

    #[test]
    fn pixels_scale_and_parse() {
        let mut ppm = b"P6\n# made by a test\n4 2\n255\n".to_vec();
        for i in 0..8u8 {
            ppm.extend([i * 30, 0, 255 - i * 30]);
        }
        let img = Rgb::from_ppm(&ppm).unwrap();
        assert_eq!((img.w, img.h), (4, 2));
        assert_eq!(&img.px[3..6], &[30, 0, 225]);
        let half = Rgb { w: 4, h: 2, px: img.px.clone() }.fit(2);
        assert_eq!((half.w, half.h), (2, 1));
        // Average of pixels 0, 1, 4, 5 in the red channel: (0 + 30 + 120 + 150) / 4.
        assert_eq!(half.px[0], 75);
        let bgra = Rgb::from_bgra(1, 1, &[1, 2, 3, 0]).unwrap();
        assert_eq!(bgra.px, vec![3, 2, 1]);
        assert!(Rgb::from_ppm(b"P5\n1 1\n255\n\0").is_none());
        let big = Rgb { w: 3000, h: 1000, px: vec![9; 3000 * 1000 * 3] };
        let t = big.thumb();
        assert_eq!((t.w, t.h), (400, 133));
    }

    #[test]
    fn a_spot_that_only_moved_is_found_again() {
        // Rows of a list, each with words of its own, drawn as dark strokes; `down` pushes all of them down.
        let list = |down: usize, same: bool| {
            let mut px = vec![250u8; 400 * 250];
            for row in 0..20usize {
                for x in 40..160usize {
                    // Strokes as irregular as those of words.
                    let mut word = (x * 7919 + if same { 0 } else { row * 104_729 } + 1) as u64;
                    for _ in 0..2 { word ^= word << 13; word ^= word >> 7; word ^= word << 17; }
                    if word % 5 < 2 { for y in 0..4 { let y = 6 + down + row * 12 + y; if y < 250 { px[y * 400 + x] = 40; } } }
                }
            }
            Thumb { w: 400, h: 250, px }
        };
        let (was, at) = (list(0, false), (0.2, 0.4));
        assert!(was.like(&was) && !was.like(&list(12, false)));
        let (x, y) = was.follow(&list(12, false), at).unwrap();
        assert!((x - 0.2).abs() < 1e-9 && (y - 0.4 - 12. / 250.).abs() < 1e-9, "one row further down: {x} {y}");
        assert_eq!(was.follow(&was, at), Some(at));
        // Rows that all look alike, a plain area, and one that is gone.
        assert_eq!(list(0, true).follow(&list(12, true), at), None);
        assert_eq!(was.follow(&list(12, false), (0.8, 0.4)), None);
        assert_eq!(was.follow(&Thumb { w: 400, h: 250, px: vec![250; 400 * 250] }, at), None);
        // One digit in a row of small print is no noise.
        let mut digit = was.clone();
        for p in &mut digit.px[100 * 400 + 300..100 * 400 + 302] { *p = 240; }
        assert!(!was.like(&digit) && was.diff(&digit, None) == 0.);
        assert!(was.like_around(&digit, [0., 0.2, 1., 1.]) && !was.like_around(&digit, [0., 0.5, 1., 1.]) && !digit.like_around(&was, [0., 0., 0.5, 1.]));
    }

    #[test]
    fn jpeg_header_and_base64() {
        // SOI, APP0 (len 4), SOF0 with height 600 and width 1280.
        let j = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x02, 0x58, 0x05, 0x00, 0x03, 0, 0, 0, 0];
        assert_eq!(jpeg_size(&j), Some((1280, 600)));
        assert_eq!(jpeg_size(b"png"), None);
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
}


#[test]
fn stale_mask_geometry_blocks_capture() {
    let window = [-900., -100., 800., 600.];
    let mut fields = SecureFields::at(Some(window));
    fields.record(Some([-800., 0., 120., 30.]));
    assert!(fields.rects(window).is_ok());
    assert!(fields.rects([0., 0., 800., 600.]).is_err());
    assert!(fields.rects([-900., -100., 1600., 1200.]).is_err());
}
