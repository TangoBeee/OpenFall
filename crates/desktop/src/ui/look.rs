//! Look settings shared across platforms: cursor & drawing colour, drawn word size,
//! and visual cursor speed. A damaged or missing file always falls back to the usual values.
#![allow(dead_code)]
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const FILE: &str = "look.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    #[default]
    Usual,
    Orange,
    Blue,
    Green,
    Red,
    Purple,
    Teal,
    Yellow,
}

impl Color {
    pub const ALL: [Color; 8] = [
        Color::Usual,
        Color::Orange,
        Color::Blue,
        Color::Green,
        Color::Red,
        Color::Purple,
        Color::Teal,
        Color::Yellow,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Color::Usual => "usual",
            Color::Orange => "orange",
            Color::Blue => "blue",
            Color::Green => "green",
            Color::Red => "red",
            Color::Purple => "purple",
            Color::Teal => "teal",
            Color::Yellow => "yellow",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Color::Usual => "Usual",
            Color::Orange => "Orange",
            Color::Blue => "Blue",
            Color::Green => "Green",
            Color::Red => "Red",
            Color::Purple => "Purple",
            Color::Teal => "Teal",
            Color::Yellow => "Yellow",
        }
    }

    /// sRGB colour of the cursor and drawings. Usual matches the existing overlay accent.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Color::Usual | Color::Orange => [255, 122, 69],
            Color::Blue => [29, 100, 232],
            Color::Green => [46, 204, 89],
            Color::Red => [217, 45, 45],
            Color::Purple => [138, 63, 214],
            Color::Teal => [32, 196, 184],
            Color::Yellow => [245, 196, 30],
        }
    }

    /// Text colour on top of `rgb()`, chosen so WCAG contrast is at least 4.5:1 for every swatch.
    /// Usual keeps the existing black badge ink on Windows/Linux.
    pub fn ink_rgb(self) -> [u8; 3] {
        match self {
            Color::Usual => [0, 0, 0],
            Color::Blue | Color::Red | Color::Purple => [255, 255, 255],
            Color::Orange | Color::Green | Color::Teal | Color::Yellow => [17, 17, 17],
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "usual" | "default" | "normal" => Some(Color::Usual),
            "orange" => Some(Color::Orange),
            "blue" => Some(Color::Blue),
            "green" => Some(Color::Green),
            "red" => Some(Color::Red),
            "purple" | "violet" => Some(Color::Purple),
            "teal" | "cyan" | "turquoise" => Some(Color::Teal),
            "yellow" | "gold" => Some(Color::Yellow),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WordSize {
    Small,
    #[default]
    Usual,
    Large,
}

impl WordSize {
    pub const ALL: [WordSize; 3] = [WordSize::Small, WordSize::Usual, WordSize::Large];

    pub fn id(self) -> &'static str {
        match self {
            WordSize::Small => "small",
            WordSize::Usual => "usual",
            WordSize::Large => "large",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            WordSize::Small => "Small",
            WordSize::Usual => "Usual",
            WordSize::Large => "Large",
        }
    }

    /// Font size in points for drawn notes and captions on the desktop overlay.
    pub fn points(self) -> f32 {
        match self {
            WordSize::Small => 11.0,
            WordSize::Usual => 13.0,
            WordSize::Large => 18.0,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "small" | "smaller" | "tiny" => Some(WordSize::Small),
            "usual" | "normal" | "medium" | "default" => Some(WordSize::Usual),
            "large" | "larger" | "big" | "bigger" => Some(WordSize::Large),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorSpeed {
    Calm,
    #[default]
    Usual,
    Fast,
}

impl CursorSpeed {
    pub const ALL: [CursorSpeed; 3] = [CursorSpeed::Calm, CursorSpeed::Usual, CursorSpeed::Fast];

    pub fn id(self) -> &'static str {
        match self {
            CursorSpeed::Calm => "calm",
            CursorSpeed::Usual => "usual",
            CursorSpeed::Fast => "fast",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CursorSpeed::Calm => "Calm",
            CursorSpeed::Usual => "Usual",
            CursorSpeed::Fast => "Fast",
        }
    }

    /// Multiplier for the shown cursor's flight animation only. Never slows or delays work.
    pub fn factor(self) -> f64 {
        match self {
            CursorSpeed::Calm => 1.8,
            CursorSpeed::Usual => 1.0,
            CursorSpeed::Fast => 0.45,
        }
    }

    /// Visual flight duration in seconds. A flight with a landing time never takes longer than
    /// that time (so the press still lands with the click); "calm" only slows flights without one.
    pub fn flight_duration(self, base: f64, has_land: bool) -> f64 {
        let base = base.clamp(0.03, 2.0);
        let factor = if has_land { self.factor().min(1.0) } else { self.factor() };
        (base * factor).clamp(0.03, if has_land { base } else { 2.0 })
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "calm" | "slow" | "slower" | "gentle" => Some(CursorSpeed::Calm),
            "usual" | "normal" | "medium" | "default" => Some(CursorSpeed::Usual),
            "fast" | "faster" | "quick" | "quicker" => Some(CursorSpeed::Fast),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub color: Color,
    pub size: WordSize,
    pub speed: CursorSpeed,
}

impl Look {
    pub fn path() -> Option<PathBuf> {
        crate::providers::config_dir().map(|d| d.join(FILE))
    }

    pub fn load() -> Self {
        Self::path().map_or_else(Self::default, |p| Self::load_from(&p))
    }

    /// Tolerant load: any damaged file or invalid field silently falls back to the usual value.
    pub fn load_from(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else { return Self::default() };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return Self::default() };
        Self::from_value(&v)
    }

    pub fn from_value(v: &serde_json::Value) -> Self {
        Self {
            color: v["color"].as_str().and_then(Color::parse).unwrap_or_default(),
            size: v["size"].as_str().and_then(WordSize::parse).unwrap_or_default(),
            speed: v["speed"].as_str().and_then(CursorSpeed::parse).unwrap_or_default(),
        }
    }

    pub fn save(&self) -> io::Result<()> {
        let path = Self::path().ok_or_else(|| io::Error::other("No settings directory"))?;
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let next = path.with_extension(format!("{}.new", std::process::id()));
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        open.open(&next)?.write_all(&serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(next, path)
    }

    pub fn event(&self, sample: bool) -> serde_json::Value {
        serde_json::json!({
            "ev": "look",
            "color": self.color.id(),
            "size": self.size.id(),
            "speed": self.speed.id(),
            "sample": sample,
        })
    }

    pub fn apply(&mut self, change: LookChange) {
        match change {
            LookChange::Color(c) => self.color = c,
            LookChange::Size(s) => self.size = s,
            LookChange::Speed(sp) => self.speed = sp,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookChange {
    Color(Color),
    Size(WordSize),
    Speed(CursorSpeed),
}

impl LookChange {
    pub fn reply(self) -> String {
        match self {
            LookChange::Color(c) => format!("Cursor and drawings are {} now.", c.id()),
            LookChange::Size(s) => format!("Screen words are {} now.", s.id()),
            LookChange::Speed(sp) => format!("Cursor speed is {} now.", sp.id()),
        }
    }
}

/// Clear voice commands for Look settings, such as "make the cursor blue" or "bigger notes".
/// Rule: "cursor"/"pointer" with a colour or speed counts; notes, labels, words, text and drawings
/// count only together with "your" or "Openfall's" (the bare name begins any request), or as an exact two-word phrase ("bigger notes",
/// "smaller notes", "larger notes", "normal notes").
pub fn wish(text: &str) -> Option<LookChange> {
    const POLITE: &[&str] = &[
        "please", "now", "the", "a", "an", "hey", "hi", "ok", "okay", "can", "could", "would",
        "will", "you", "just", "to", "in", "into", "your", "openfall", "openfall's", "openfalls",
        "make", "change", "set", "switch", "use", "turn", "be", "bit", "little", "for", "me",
        "color", "colour", "size", "speed", "text", "words", "of", "on", "screen", "back",
        "reset", "down", "up",
    ];
    const FORBIDDEN: &[&str] = &[
        "draw", "drawing", "circle", "arrow", "box", "line", "underline", "highlight", "sketch",
        "open", "close", "delete", "remove", "click", "move", "point", "search", "find", "take",
        "write", "edit", "save", "what", "why", "how", "explain", "is", "are", "and", "then",
        "button", "app", "word", "pages", "docs", "chrome", "safari", "firefox", "window",
    ];
    let lower = text.to_lowercase().replace('’', "'").replace('-', " ");
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() || words.len() > 10 {
        return None;
    }
    if words.len() == 2 && words[1] == "notes" {
        return match words[0] {
            "bigger" | "larger" => Some(LookChange::Size(WordSize::Large)),
            "smaller" => Some(LookChange::Size(WordSize::Small)),
            "normal" => Some(LookChange::Size(WordSize::Usual)),
            _ => None,
        };
    }
    if words.iter().any(|w| FORBIDDEN.contains(w)) {
        return None;
    }
    let has_cursor = words.iter().any(|w| matches!(*w, "cursor" | "pointer"));
    let has_owner = words.iter().any(|w| matches!(*w, "your" | "openfall's" | "openfalls"));
    let has_notes = has_owner && words.iter().any(|w| matches!(*w, "notes" | "labels" | "captions" | "drawings"));
    let has_note_size = has_owner && words.contains(&"note") && words.contains(&"size") && !words.contains(&"in");
    let has_words = has_owner
        && (has_note_size || words.iter().any(|w| matches!(*w, "words" | "text" | "labels" | "captions" | "notes")));
    if !has_cursor && !has_notes && !has_words {
        return None;
    }
    let has_speed_word = words.contains(&"speed") || words.iter().any(|w| matches!(*w, "calm" | "slow" | "slower" | "gentle" | "fast" | "faster" | "quick" | "quicker"));
    let has_size_word = words.contains(&"size") || words.iter().any(|w| matches!(*w, "small" | "smaller" | "tiny" | "large" | "larger" | "big" | "bigger" | "medium"));

    let mut found_color = None;
    let mut found_size = None;
    let mut found_speed = None;
    let mut unknown = 0usize;

    for &w in &words {
        if matches!(w, "cursor" | "pointer" | "notes" | "labels" | "captions" | "drawings")
            || (has_note_size && w == "note")
            || POLITE.contains(&w)
        {
            continue;
        }
        if matches!(w, "default" | "usual" | "normal") {
            if has_cursor && has_speed_word {
                found_speed = Some(CursorSpeed::Usual);
            } else if has_words && (has_size_word || !has_cursor) {
                found_size = Some(WordSize::Usual);
            } else if has_cursor || has_notes {
                found_color = Some(Color::Usual);
            } else {
                unknown += 1;
            }
            continue;
        }
        if (has_cursor || has_notes) && found_color.is_none() {
            if let Some(c) = Color::parse(w) {
                found_color = Some(c);
                continue;
            }
        }
        if has_words && found_size.is_none() {
            if let Some(sz) = WordSize::parse(w) {
                found_size = Some(sz);
                continue;
            }
        }
        if has_cursor && found_speed.is_none() {
            if let Some(sp) = CursorSpeed::parse(w) {
                found_speed = Some(sp);
                continue;
            }
        }
        unknown += 1;
    }
    if unknown > 0 {
        return None;
    }
    match (found_color, found_size, found_speed) {
        (Some(c), None, None) => Some(LookChange::Color(c)),
        (None, Some(s), None) => Some(LookChange::Size(s)),
        (None, None, Some(sp)) => Some(LookChange::Speed(sp)),
        _ => None,
    }
}

/// Relative luminance per WCAG 2.1.
pub fn luminance([r, g, b]: [u8; 3]) -> f64 {
    let lin = |c: u8| {
        let s = f64::from(c) / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// WCAG 2.1 contrast ratio between two sRGB colours (1.0 to 21.0).
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_colour_meets_wcag_aa_contrast() {
        assert_eq!(Color::ALL.len(), 8);
        assert_eq!(Color::default(), Color::Usual);
        for c in Color::ALL {
            let ratio = contrast_ratio(c.rgb(), c.ink_rgb());
            assert!(ratio >= 4.5, "{} contrast {ratio:.2} < 4.5", c.id());
        }
        // Dark note plate used behind drawn labels on desktop & Mac.
        assert!(contrast_ratio([250, 248, 242], [28, 26, 24]) >= 4.5);
    }

    #[test]
    fn damaged_or_missing_settings_file_uses_usual_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        assert_eq!(Look::load_from(&path), Look::default());

        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(Look::load_from(&path), Look::default());

        std::fs::write(&path, br#"{"color":"magenta","size":"huge","speed":99}"#).unwrap();
        assert_eq!(Look::load_from(&path), Look::default());

        std::fs::write(&path, br#"{"color":"teal","size":"broken"}"#).unwrap();
        assert_eq!(Look::load_from(&path), Look { color: Color::Teal, size: WordSize::Usual, speed: CursorSpeed::Usual });

        let custom = Look { color: Color::Blue, size: WordSize::Large, speed: CursorSpeed::Calm };
        custom.save_to(&path).unwrap();
        assert_eq!(Look::load_from(&path), custom);
    }

    #[test]
    fn voice_commands_match_look_changes_and_reject_lookalikes() {
        for (said, want) in [
            ("make the cursor blue", LookChange::Color(Color::Blue)),
            ("make the cursor orange", LookChange::Color(Color::Orange)),
            ("Openfall, cursor green please", LookChange::Color(Color::Green)),
            ("change cursor color to purple", LookChange::Color(Color::Purple)),
            ("default cursor color", LookChange::Color(Color::Usual)),
            ("normal cursor colour", LookChange::Color(Color::Usual)),
            ("usual cursor colour", LookChange::Color(Color::Usual)),
            ("your drawings in blue", LookChange::Color(Color::Blue)),
            ("make your drawings teal", LookChange::Color(Color::Teal)),
            ("bigger notes", LookChange::Size(WordSize::Large)),
            ("smaller notes", LookChange::Size(WordSize::Small)),
            ("larger notes", LookChange::Size(WordSize::Large)),
            ("normal notes", LookChange::Size(WordSize::Usual)),
            ("make your notes bigger", LookChange::Size(WordSize::Large)),
            ("make your notes smaller", LookChange::Size(WordSize::Small)),
            ("openfall's text larger", LookChange::Size(WordSize::Large)),
            ("your usual note size", LookChange::Size(WordSize::Usual)),
            ("calm cursor", LookChange::Speed(CursorSpeed::Calm)),
            ("slow down the cursor", LookChange::Speed(CursorSpeed::Calm)),
            ("faster cursor", LookChange::Speed(CursorSpeed::Fast)),
            ("usual cursor speed", LookChange::Speed(CursorSpeed::Usual)),
        ] {
            assert_eq!(wish(said), Some(want), "{said}");
        }
        for other in [
            "",
            "blue",
            "draw a blue circle",
            "draw a blue arrow to Save",
            "highlight it in blue",
            "open Notes",
            "make a bigger note in Notes",
            "take notes",
            "delete my notes",
            "move the cursor to the blue button",
            "make the cursor blue and open Safari",
            "what color is the cursor",
            "why is the cursor slow",
            "make the text bigger in Word",
            "search for blue cursor",
            "make the text bigger",
            "openfall, make the text bigger",
            "make the words smaller",
            "make the text on the screen larger",
            "make the labels bigger",
            "make the captions yellow",
            "make the drawings blue",
            "change the text size to large",
            "turn the notes green",
            "make my notes bigger",
            "make it bigger",
            "move the cursor down",
            "put the cursor at the end",
            "set the pointer speed in System Settings to fast",
            "make the pointer bigger in the accessibility settings",
        ] {
            assert_eq!(wish(other), None, "{other}");
        }
    }

    #[test]
    fn cursor_speed_respects_landing_time_and_never_delays_show_work() {
        assert!(CursorSpeed::Calm.factor() > CursorSpeed::Usual.factor());
        assert!(CursorSpeed::Fast.factor() < CursorSpeed::Usual.factor());
        // With a landing time, calm never exceeds it; fast may arrive earlier.
        assert!((CursorSpeed::Calm.flight_duration(0.25, true) - 0.25).abs() < 1e-9);
        assert!((CursorSpeed::Usual.flight_duration(0.25, true) - 0.25).abs() < 1e-9);
        assert!(CursorSpeed::Fast.flight_duration(0.25, true) < 0.25);
        // Without a landing time (home, idle, pointing), calm slows the flight.
        assert!(CursorSpeed::Calm.flight_duration(0.25, false) > 0.25);
        assert!((CursorSpeed::Usual.flight_duration(0.25, false) - 0.25).abs() < 1e-9);
        assert!(CursorSpeed::Fast.flight_duration(0.25, false) < 0.25);
        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut show = crate::ui::show::Show::recorded(log);
        show.aim([100., 200., 40., 20.], "Click");
        let usual_wait = show.arrival();
        // Changing Look speed in memory/file never alters Show's arrival or work timing.
        let dir = tempfile::tempdir().unwrap();
        let calm = Look { color: Color::Blue, size: WordSize::Large, speed: CursorSpeed::Calm };
        calm.save_to(&dir.path().join(FILE)).unwrap();
        let mut show2 = crate::ui::show::Show::recorded(std::sync::Arc::new(std::sync::Mutex::new(Vec::new())));
        show2.aim([100., 200., 40., 20.], "Click");
        let after_calm = show2.arrival();
        assert!(usual_wait.abs_diff(after_calm) < std::time::Duration::from_millis(25));
    }
}
