//! Lone digits and letters, as on tiles, keys and boards. A reader made for lines of text skips many of
//! them, and a frame around them confuses it. So they are found by their shape first: something as tall as
//! a letter in one colour, with nothing but plain ground around it. Each is then read by itself.
use crate::capture::shot::Rgb;
/// Left, top, width, height in pixels.
pub type Spot = [usize; 4];

/// At most this many: each takes a few milliseconds.
const MOST: usize = 64;

/// What looks like one to three characters.
pub fn marks(img: &Rgb) -> Vec<Spot> {
    let (w, h) = (img.w, img.h);
    if w < 8 || h < 8 || img.px.len() < w * h * 3 { return vec![]; }
    let near = |a: usize, b: usize| (0..3).all(|c| img.px[a * 3 + c].abs_diff(img.px[b * 3 + c]) < 24);
    // Regions of one colour.
    let mut up: Vec<u32> = (0..(w * h) as u32).collect();
    fn root(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize]; } i }
    for y in 0..h { for x in 0..w {
        let i = y * w + x;
        for (is, j) in [(x > 0, i.wrapping_sub(1)), (y > 0, i.wrapping_sub(w))] {
            if is && near(i, j) { let (a, b) = (root(&mut up, i as u32), root(&mut up, j as u32)); if a != b { up[a.max(b) as usize] = a.min(b); } }
        }
    } }
    // Left, top, right, bottom and size of each. The root is its first pixel, so it comes before all others.
    let mut at = vec![u32::MAX; w * h];
    let mut all: Vec<([usize; 4], usize)> = vec![];
    for i in 0..w * h {
        let r = root(&mut up, i as u32) as usize;
        let (x, y) = (i % w, i / w);
        if at[r] == u32::MAX { at[r] = all.len() as u32; all.push(([x, y, x, y], 0)); }
        let (b, n) = &mut all[at[r] as usize];
        *b = [b[0].min(x), b[1], b[2].max(x), y];
        *n += 1;
    }
    let size = |b: &[usize; 4]| (b[2] - b[0] + 1) * (b[3] - b[1] + 1);
    let holds = |a: &[usize; 4], b: &[usize; 4]| a != b && a[0] <= b[0] && a[1] <= b[1] && a[2] >= b[2] && a[3] >= b[3];
    // What a box is filled with. A frame around one is no letter, and neither is a full box.
    let solid: Vec<[usize; 4]> = all.iter().filter(|(b, n)| b[3] - b[1] >= 11 && (b[2] - b[0]) * 2 > b[3] - b[1] && *n * 100 >= size(b) * 60).map(|a| a.0).collect();
    let mut found: Vec<[usize; 4]> = all.iter().filter(|(b, n)| {
        let (bw, bh) = (b[2] - b[0] + 1, b[3] - b[1] + 1);
        bh >= 12 && bh <= 400 && bw * 10 >= bh && bw * 2 <= bh * 3 && *n * 10 >= bw * bh && *n >= 24 && b[0] > 0 && b[1] > 0 && b[2] + 1 < w && b[3] + 1 < h
            && !(bw * 2 > bh && *n * 100 >= size(b) * 70) && !solid.iter().any(|i| holds(b, i) && size(i) * 100 >= size(b) * 65)
    }).map(|a| a.0).collect();
    // The hole of a nought is no letter of its own.
    let whole = found.clone();
    found.retain(|a| !whole.iter().any(|b| holds(b, a)));
    // The digits of one number stand side by side. A 1 leaves more room than others.
    found.sort();
    let mut one: Vec<[usize; 4]> = vec![];
    for b in found {
        let tall = b[3] - b[1] + 1;
        match one.iter_mut().find(|a| { let high = a[3] - a[1] + 1; b[0] <= a[2] + tall.min(high) / 2 && b[1].abs_diff(a[1]) * 4 < tall && b[3].abs_diff(a[3]) * 4 < tall }) {
            Some(a) => *a = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
            None => one.push(b),
        }
    }
    one.into_iter().filter_map(|b| {
        let (bw, bh) = (b[2] - b[0] + 1, b[3] - b[1] + 1);
        if bw > bh * 3 { return None; }
        // A thin letter may have come apart: then a little more belongs to it.
        (0..=bh / 4).step_by(2).filter(|m| b[0] > m + 2 && b[1] > m + 2).map(|m| [b[0] - m, b[1] - m, b[2] + m, b[3] + m]).find(|b| plain(img, *b))
    }).take(MOST).map(|[l, t, r, b]| [l, t, r - l + 1, b - t + 1]).collect()
}
/// All around it is one colour.
fn plain(img: &Rgb, [l, t, r, b]: [usize; 4]) -> bool {
    let gap = ((b - t) / 8).max(2);
    if l < gap || t < gap || r + gap >= img.w || b + gap >= img.h { return false; }
    let (l, t, r, b) = (l - gap, t - gap, r + gap, b + gap);
    let of = |x: usize, y: usize| &img.px[(y * img.w + x) * 3..][..3];
    let ground = of(l, t);
    let around = (l..=r).flat_map(|x| [(x, t), (x, b)]).chain((t..=b).flat_map(|y| [(l, y), (r, y)]));
    let (mut same, mut n) = (0, 0);
    for (x, y) in around { n += 1; if of(x, y).iter().zip(ground).all(|(a, b)| a.abs_diff(*b) < 40) { same += 1; } }
    same * 20 >= n * 19
}
/// It alone, on its own ground, with as much room around it as the quick reader wants.
pub fn alone(img: &Rgb, [x, y, w, h]: Spot) -> Rgb {
    let gap = (h / 8).max(2);
    let ground = img.px[((y - gap) * img.w + x - gap) * 3..][..3].to_vec();
    let edge = h / 2 + gap;
    let (aw, ah) = (w + 2 * edge, h + 2 * edge);
    let mut px = ground.repeat(aw * ah);
    // One pixel more than itself: its soft edge.
    for r in 0..h + 2 { px[((r + edge - 1) * aw + edge - 1) * 3..][..(w + 2) * 3].copy_from_slice(&img.px[((y + r - 1) * img.w + x - 1) * 3..][..(w + 2) * 3]); }
    Rgb { w: aw, h: ah, px }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bitmap(b: &[u8]) -> Rgb {
        let at = |i: usize| i32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let (from, w, high, each) = (at(10) as usize, at(18) as usize, at(22), b[28] as usize / 8);
        let (h, row) = (high.unsigned_abs() as usize, (w * each).div_ceil(4) * 4);
        let px = (0..h).flat_map(|y| { let y = if high > 0 { h - 1 - y } else { y }; (0..w).flat_map(move |x| { let i = from + y * row + x * each; [b[i + 2], b[i + 1], b[i]] }) }).collect();
        Rgb { w, h, px }
    }
    /// Tiles with a number each, in two looks, as in a memory test: every one of them is read, in good time.
    #[test]
    #[cfg_attr(not(target_os = "macos"), ignore = "needs the reader of this system")]
    fn every_number_on_a_tile_is_read() {
        crate::capture::ocr::warm();
        for name in ["tiles-a.png", "tiles-b.png", "tiles-c.png", "tiles-d.png", "tiles-e.png"] {
            let to = std::env::temp_dir().join(format!("openfall-test-{}-{name}.bmp", std::process::id()));
            let done = std::process::Command::new("sips").args(["-s", "format", "bmp"]).arg(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).arg("--out").arg(&to).output().unwrap();
            assert!(done.status.success());
            let img = bitmap(&std::fs::read(&to).unwrap());
            let _ = std::fs::remove_file(&to);
            let from = std::time::Instant::now();
            let all = crate::capture::ocr::read_marks(&img);
            let took = from.elapsed();
            let mut got: Vec<u32> = all.iter().flat_map(|l| l.0.split_whitespace()).filter_map(|t| t.parse().ok()).collect();
            got.sort();
            println!("{name}: {} in {took:?}, {} marks looked for", got.len(), marks(&img).len());
            if std::env::var("MARKS").is_ok() { for m in marks(&img) { println!("{m:?} {:?}", crate::capture::ocr::read_marks(&alone(&img, m)).iter().map(|l| l.0.clone()).collect::<Vec<_>>()); } }
            assert_eq!(got, (1..=20).collect::<Vec<_>>(), "{name}: {all:?}");
        }
    }
    /// The reader of this system takes 66 for 99 when it stands alone, and a nought for a letter.
    #[test]
    #[cfg_attr(not(target_os = "macos"), ignore = "needs the reader of this system")]
    fn numbers_are_read_as_they_stand() {
        for name in ["66", "60", "960", "0"] {
            let to = std::env::temp_dir().join(format!("openfall-test-{}-number-{name}.bmp", std::process::id()));
            let done = std::process::Command::new("sips").args(["-s", "format", "bmp"]).arg(format!("{}/tests/fixtures/number-{name}.png", env!("CARGO_MANIFEST_DIR"))).arg("--out").arg(&to).output().unwrap();
            assert!(done.status.success());
            let img = bitmap(&std::fs::read(&to).unwrap());
            let _ = std::fs::remove_file(&to);
            assert_eq!(crate::capture::ocr::read_marks(&img).into_iter().map(|l| l.0).collect::<Vec<_>>(), [name]);
        }
    }
}
