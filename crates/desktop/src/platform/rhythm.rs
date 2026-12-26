//! Typing one key at a time, as pages expect it, and as quickly as apps take it.
//!
//! Nobody waits for keys that are only slow to look at. Where a page loses letters at that speed,
//! the text is typed again at the pace of a very quick person, and so is the rest of that request.
//! `OPENFALL_PACE=slow` always types like that. Measured over 136 million keystrokes (Dhakal et al.,
//! CHI 2018), quick typists leave about 120 ms between keys and nobody goes much below 60 ms.
use std::{sync::atomic::{AtomicBool, Ordering}, time::Duration};

/// Between two keys, in ms, and the most that a whole text takes: longer ones go several letters at a time.
const QUICK: (f64, f64) = (4., 600.);
const HAND: f64 = 50.;
/// By hand no text takes longer than this to appear: a search about 0.7 s, a page of text 1.5 s.
fn longest(count: f64) -> f64 { (700. + count).min(1500.) }
/// Shorter gaps than this are not visible: several keys go together instead.
const SHORTEST: f64 = 12.;

/// The person wants to follow what is done, step by step.
pub(crate) fn slow() -> bool {
    static SLOW: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SLOW.get_or_init(|| std::env::var("OPENFALL_PACE").as_deref() == Ok("slow"))
}
static LOST: AtomicBool = AtomicBool::new(false);
/// An app lost letters: from here on they come at a pace that every app takes.
pub(crate) fn careful() { LOST.store(true, Ordering::Relaxed); }

/// Does `c` belong to the character before it (accents, joined emoji)?
fn joins(before: char, c: char) -> bool {
    let c32 = c as u32;
    before == '\u{200d}' || c == '\u{200d}'
        || matches!(c32, 0x300..=0x36f | 0xfe00..=0xfe0f | 0x20d0..=0x20ff | 0x1f3fb..=0x1f3ff | 0xe0020..=0xe007f)
        || (matches!(c32, 0x1f1e6..=0x1f1ff) && matches!(before as u32, 0x1f1e6..=0x1f1ff))
}

/// What to press, and how long until the next one. Line breaks and tabs stand alone.
pub(crate) fn beats(text: &str) -> Vec<(String, Duration)> { paced(text, slow() || LOST.load(Ordering::Relaxed)) }

fn paced(text: &str, by_hand: bool) -> Vec<(String, Duration)> {
    let count = text.chars().count().max(1) as f64;
    let key = if by_hand { HAND.min(longest(count) / count) } else { QUICK.0 };
    // At most 16: longer strings in one key event get cut off by the system.
    let together = if by_hand { SHORTEST / key } else { count * QUICK.0 / QUICK.1 }.ceil().clamp(1., 16.) as usize;
    let mut out: Vec<(String, Duration)> = vec![];
    let (mut last, mut size) = (' ', 0);
    for (i, c) in text.chars().enumerate() {
        let alone = |c: char| matches!(c, '\n' | '\t');
        let join = i > 0 && !alone(c) && !alone(last) && (joins(last, c) || size < together);
        // By hand a new word takes a moment longer, a space comes easily, and no two gaps are equal.
        let wobble = 0.8 + 0.4 * ((i as f64 * 0.618 + c as u32 as f64 * 0.377).fract());
        let gap = if by_hand { key * wobble * match last { ' ' | '\n' if i > 0 => 1.2, _ if c == ' ' => 0.85, _ => 1. } } else { key };
        let gap = Duration::from_secs_f64(gap / 1000.);
        match out.last_mut().filter(|_| join) {
            Some((s, d)) => { s.push(c); if by_hand { *d += gap; } size += 1; }
            None => { out.push((c.to_string(), gap)); size = 1; }
        }
        last = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn total(b: &[(String, Duration)]) -> f64 { b.iter().map(|x| x.1.as_secs_f64()).sum() }

    #[test]
    fn short_text_goes_key_by_key_and_long_text_does_not_hold_things_up() {
        let b = paced("the height of mount everest in feet", false);
        assert_eq!(b.len(), 35);
        assert!(total(&b) < 0.2, "{}", total(&b));
        let long = "word ".repeat(900);
        let b = paced(&long, false);
        assert!(total(&b) < 1.3, "{}", total(&b));
        assert!(b.iter().all(|x| x.0.chars().count() <= 16));
        assert_eq!(b.iter().map(|x| x.0.as_str()).collect::<String>(), long);
    }
    #[test]
    fn by_hand_it_looks_like_a_quick_person() {
        let b = paced("masala dosa", true);
        assert_eq!(b.len(), 11);
        assert!((0.4..0.7).contains(&total(&b)), "{}", total(&b));
        assert!((0.5..0.9).contains(&total(&paced("the height of mount everest in feet", true))));
        assert!(b.windows(2).any(|w| w[0].1 != w[1].1), "an even beat looks like a machine");
        let long = "word ".repeat(900);
        let b = paced(&long, true);
        assert!(total(&b) < 1.9, "{}", total(&b));
        assert!(b.iter().all(|x| x.0.chars().count() <= 16));
        assert_eq!(b.iter().map(|x| x.0.as_str()).collect::<String>(), long);
    }
    #[test]
    fn nothing_is_lost_or_split() {
        for t in ["", "a", "né e\u{301}", "👨\u{200d}👩\u{200d}👧 ok 👍🏽 🇮🇳", "one\n\ttwo\n"] {
            for by_hand in [false, true] {
                assert_eq!(paced(t, by_hand).iter().map(|x| x.0.as_str()).collect::<String>(), t);
            }
        }
        assert_eq!(paced("👨\u{200d}👩\u{200d}👧", true).len(), 1);
        assert_eq!(paced("👍🏽", false).len(), 1);
        assert_eq!(paced("a\nb", false).len(), 3, "line breaks are keys of their own");
    }
}
