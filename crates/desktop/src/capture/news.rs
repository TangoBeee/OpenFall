//! What is new between two pictures of a window, in full size. The small grey copy tells that a page
//! came; this tells that a box was ticked or a tool chosen, however small that shows.
use super::shot::Rgb;

/// Parts this large are looked at as one, in pixels.
const CELL: usize = 12;
/// Fewer pixels than these are no news.
const LEAST: usize = 10;

/// A place where something changed: left, top, right and bottom, and how many pixels of it did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: [usize; 4],
    pub pixels: usize,
}
impl Spot {
    /// The cursor in a text comes and goes by itself.
    pub fn caret(&self) -> bool { self.at[2] - self.at[0] <= 3 && (8..=60).contains(&(self.at[3] - self.at[1])) }
    pub fn within(&self, [l, t, r, b]: [f64; 4]) -> bool {
        self.at[0] as f64 >= l && self.at[1] as f64 >= t && self.at[2] as f64 <= r && self.at[3] as f64 <= b
    }
    fn meets(&self, other: &Spot) -> bool {
        self.at[0] < other.at[2] && other.at[0] < self.at[2] && self.at[1] < other.at[3] && other.at[1] < self.at[3]
    }
}

/// Where these two pictures differ. None when they cannot be compared.
pub fn news(a: &Rgb, b: &Rgb) -> Option<Vec<Spot>> {
    if (a.w, a.h) != (b.w, b.h) || a.w == 0 || a.px.len() != b.px.len() || a.px.len() != a.w * a.h * 3 { return None; }
    let (cols, rows) = (a.w.div_ceil(CELL), a.h.div_ceil(CELL));
    let mut cells: Vec<Option<Spot>> = vec![None; cols * rows];
    for (y, (p, q)) in a.px.chunks_exact(a.w * 3).zip(b.px.chunks_exact(a.w * 3)).enumerate() {
        // Most rows are the very same, and that is told at once.
        if p == q { continue; }
        for (c, (p, q)) in p.chunks(CELL * 3).zip(q.chunks(CELL * 3)).enumerate() {
            if p == q { continue; }
            for (i, (p, q)) in p.chunks_exact(3).zip(q.chunks_exact(3)).enumerate() {
                if (0..3).map(|k| u32::from(p[k].abs_diff(q[k]))).sum::<u32>() <= 48 { continue; }
                let x = c * CELL + i;
                let s = cells[y / CELL * cols + c].get_or_insert(Spot { at: [x, y, x + 1, y + 1], pixels: 0 });
                s.at = [s.at[0].min(x), s.at[1].min(y), s.at[2].max(x + 1), s.at[3].max(y + 1)];
                s.pixels += 1;
            }
        }
    }
    // What touches is one thing.
    let mut out = vec![];
    for i in 0..cells.len() {
        let Some(mut all) = cells[i].take() else { continue };
        let mut next = vec![i];
        while let Some(j) = next.pop() {
            let (x, y) = (j % cols, j / cols);
            for n in (y.saturating_sub(1)..(y + 2).min(rows)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(cols)).map(move |x| y * cols + x)) {
                let Some(s) = cells[n].take() else { continue };
                all.at = [all.at[0].min(s.at[0]), all.at[1].min(s.at[1]), all.at[2].max(s.at[2]), all.at[3].max(s.at[3])];
                all.pixels += s.pixels;
                next.push(n);
            }
        }
        if all.pixels >= LEAST { out.push(all); }
    }
    Some(out)
}

/// The ones of these that touch none of `others`: what moved before already says nothing.
pub fn apart(spots: Vec<Spot>, others: &[Spot]) -> Vec<Spot> {
    spots.into_iter().filter(|s| !others.iter().any(|o| s.meets(o))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn page() -> Rgb { Rgb { w: 300, h: 200, px: vec![240; 300 * 200 * 3] } }
    fn paint(img: &mut Rgb, [x, y, w, h]: [usize; 4], to: u8) {
        for j in y..y + h { for i in x..x + w { img.px[(j * 300 + i) * 3..][..3].fill(to); } }
    }
    #[test]
    fn small_changes_are_found_where_they_are() {
        let (a, mut b) = (page(), page());
        assert_eq!(news(&a, &b), Some(vec![]));
        // A tick in a box, across four cells, and words at the other end.
        paint(&mut b, [20, 20, 8, 8], 30);
        paint(&mut b, [200, 150, 60, 9], 90);
        let all = news(&a, &b).unwrap();
        assert_eq!(all, vec![Spot { at: [20, 20, 28, 28], pixels: 64 }, Spot { at: [200, 150, 260, 159], pixels: 540 }]);
        assert!(all[0].within([10., 10., 40., 40.]) && !all[1].within([10., 10., 40., 40.]) && !all[0].caret());
        // What turned there before the click is no answer to it.
        assert_eq!(apart(all.clone(), &all[1..]), all[..1].to_vec());
        assert!(news(&a, &Rgb { w: 200, h: 300, px: b.px.clone() }).is_none());
    }
    #[test]
    fn a_cursor_and_noise_are_no_news() {
        let (a, mut b) = (page(), page());
        paint(&mut b, [100, 40, 2, 18], 0);
        assert!(news(&a, &b).unwrap()[0].caret());
        let mut c = page();
        for (i, v) in c.px.iter_mut().enumerate() { *v = 232 + (i * 7 % 16) as u8; }
        paint(&mut c, [50, 50, 3, 3], 0);
        assert_eq!(news(&a, &c), Some(vec![]), "nine pixels and a picture that was pressed small");
    }
    #[test]
    fn it_takes_no_time() {
        let a = Rgb { w: 1512, h: 982, px: vec![200; 1512 * 982 * 3] };
        let mut b = a.clone();
        for p in b.px.iter_mut().step_by(5000) { *p = 0; }
        let begun = std::time::Instant::now();
        for _ in 0..10 { std::hint::black_box(news(&a, &b)); }
        assert!(begun.elapsed().as_millis() < 1500, "{:?}", begun.elapsed() / 10);
    }
}
