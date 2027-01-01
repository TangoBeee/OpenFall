#![cfg_attr(any(target_os = "macos", target_os = "android"), allow(dead_code))]
//! Plain-data live preview cards for background web tasks (no window dependency).
//! Shared by the Windows/Linux bar (`ui/bar.rs`) and mirrored by `native/macos/BackgroundCard.swift`.

/// Minimum interval between accepted preview frames per card (~2.5 fps max when changing).
pub const MIN_FRAME_INTERVAL_MS: u64 = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardState {
    Waiting,
    Running,
    PausedForUser,
    Done,
    Stopped,
    Blocked,
}
impl CardState {
    /// Nothing goes on there any more: it is a window like any other then, and steps aside while a task works.
    pub fn over(self) -> bool { matches!(self, Self::Done | Self::Stopped | Self::Blocked) }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveCard {
    pub id: String,
    pub title: String,
    pub step: String,
    pub url: String,
    pub frame_jpeg: Option<Vec<u8>>,
    pub cursor: Option<[u16;2]>,
    pub frame_hash: u64,
    pub last_frame_ms: u64,
    pub state: CardState,
    pub answer: Option<String>,
    pub sources: Vec<String>,
}

impl LiveCard {
    pub fn new(id: String, title: String, state: CardState, step: String) -> Self {
        Self {
            id,
            title,
            step,
            url: String::new(),
            frame_jpeg: None,
            cursor: None,
            frame_hash: 0,
            last_frame_ms: 0,
            state,
            answer: None,
            sources: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardEvent {
    Cursor { id:String, point:[u16;2] },
    Start { id: String, title: String, step: String },
    Update { id: String, step: String, url: String, frame_jpeg: Option<Vec<u8>> },
    Paused { id: String, url: String },
    Resumed { id: String },
    /// It turned out to need the desktop: an ordinary task now, without a card.
    Gone { id: String },
    Done { id: String, ok: bool, answer: String, sources: Vec<String> },
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h
}

/// Parse an engine stderr `\u{1}bg ...` control line into a `CardEvent`.
pub fn parse_wire(line: &str) -> Option<CardEvent> {
    let rest = line.strip_prefix("\u{1}bg ")?;
    let (kind, json_str) = rest.split_once(' ')?;
    let v: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let id = v["id"].as_str()?.to_owned();
    match kind {
        "start" => Some(CardEvent::Start {
            id,
            title: v["title"].as_str().unwrap_or("Background task").to_owned(),
            step: v["step"].as_str().unwrap_or("Starting…").to_owned(),
        }),
        "cursor" => Some(CardEvent::Cursor { id, point:[(v["x"].as_f64()?*1000.) as u16,(v["y"].as_f64()?*1000.) as u16] }),
        "update" => {
            let frame_jpeg = v["frame"]
                .as_str()
                .and_then(decode_b64);
            Some(CardEvent::Update {
                id,
                step: v["step"].as_str().unwrap_or_default().to_owned(),
                url: v["url"].as_str().unwrap_or_default().to_owned(),
                frame_jpeg,
            })
        }
        "paused" => Some(CardEvent::Paused {
            id,
            url: v["url"].as_str().unwrap_or_default().to_owned(),
        }),
        "resumed" => Some(CardEvent::Resumed { id }),
        "gone" => Some(CardEvent::Gone { id }),
        "done" => {
            let sources = v["sources"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect();
            Some(CardEvent::Done {
                id,
                ok: v["ok"].as_bool().unwrap_or(false),
                answer: without_counts(v["answer"].as_str().unwrap_or_default()).to_owned(),
                sources,
            })
        }
        _ => None,
    }
}

/// "… · 1 verified, 1 not · 7.5s": how it went is for the log, not for the person. The Mac's bar does the same.
pub(crate) fn without_counts(text: &str) -> &str {
    let mut text = text.trim();
    while let Some((rest, last)) = text.rsplit_once('·') {
        let last = last.trim();
        let time = last.strip_suffix('s').is_some_and(|n| n.parse::<f64>().is_ok());
        let count = last.contains("verified") && last.starts_with(|c: char| c.is_ascii_digit()) && last.split([' ', ',']).all(|w| matches!(w, "" | "step" | "steps" | "verified" | "not") || w.parse::<u32>().is_ok());
        if !time && !count { break; }
        text = rest.trim_end();
    }
    text
}
#[test]
fn a_card_shows_no_counts() {
    assert_eq!(without_counts("The article is open · 1 verified, 1 not · 7.5s"), "The article is open");
    assert_eq!(without_counts("Done · 3 steps verified · 12.0s"), "Done");
    assert_eq!(without_counts("Rice · 2 kg · 90 rupees"), "Rice · 2 kg · 90 rupees");
}

fn decode_b64(data: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(data.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0);
    for c in data.trim_end_matches('=').bytes() {
        let n = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | n as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    (!bytes.is_empty()).then_some(bytes)
}

/// Ordered stack of live preview cards in a lower corner of the screen.
#[derive(Default, Clone, Debug)]
pub struct CardDeck {
    pub cards: Vec<LiveCard>,
}

impl CardDeck {
    pub fn add_waiting(&mut self, id: String, title: String) {
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
            c.title = title;
            c.state = CardState::Waiting;
            c.step = "Waiting in line…".into();
        } else {
            self.cards.push(LiveCard::new(id, title, CardState::Waiting, "Waiting in line…".into()));
        }
    }

    /// Ensure queued background tasks show a waiting card before they start.
    pub fn sync_waiting(&mut self, tasks: &super::tasks::Tasks) {
        for job in &tasks.backlog {
            if super::tasks::is_background_text(&job.last_text) && self.get(&job.id).is_none() {
                self.add_waiting(job.id.clone(), job.label());
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&LiveCard> {
        self.cards.iter().find(|c| c.id == id)
    }

    /// Apply an engine event. Returns `true` when visible card state or frame changed.
    pub fn apply(&mut self, event: CardEvent, now_ms: u64) -> bool {
        match event {
            CardEvent::Cursor { id, point } => {
                let Some(card) = self.cards.iter_mut().find(|c| c.id==id) else { return false };
                card.cursor = Some(point);
                true
            }
            CardEvent::Start { id, title, step } => {
                if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
                    c.title = title;
                    c.step = step;
                    c.state = CardState::Running;
                    c.answer = None;
                } else {
                    self.cards.push(LiveCard::new(id, title, CardState::Running, step));
                }
                true
            }
            CardEvent::Update { id, step, url, frame_jpeg } => {
                let c = match self.cards.iter_mut().find(|c| c.id == id) {
                    Some(c) => c,
                    None => {
                        self.cards.push(LiveCard::new(id, "Background task".into(), CardState::Running, String::new()));
                        self.cards.last_mut().unwrap()
                    }
                };
                let mut changed = false;
                if !step.is_empty() && c.step != step {
                    c.step = step;
                    changed = true;
                }
                if !url.is_empty() && c.url != url {
                    c.url = url;
                    changed = true;
                }
                if let Some(bytes) = frame_jpeg {
                    let h = fnv1a(&bytes);
                    let elapsed = now_ms.saturating_sub(c.last_frame_ms);
                    if h != c.frame_hash && (c.frame_jpeg.is_none() || elapsed >= MIN_FRAME_INTERVAL_MS) {
                        c.frame_hash = h;
                        c.last_frame_ms = now_ms;
                        c.frame_jpeg = Some(bytes);
                        changed = true;
                    }
                }
                changed
            }
            CardEvent::Paused { id, url } => {
                if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
                    c.state = CardState::PausedForUser;
                    c.step = "Waiting for you…".into();
                    if !url.is_empty() {
                        c.url = url;
                    }
                    true
                } else {
                    false
                }
            }
            CardEvent::Resumed { id } => {
                if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
                    c.state = CardState::Running;
                    c.step = "Continuing…".into();
                    true
                } else {
                    false
                }
            }
            CardEvent::Gone { id } => {
                let had = self.get(&id).is_some();
                self.dismiss(&id);
                had
            }
            CardEvent::Done { id, ok, answer, sources } => {
                if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
                    let bot = answer.to_ascii_lowercase().contains("bot check");
                    c.state = if ok {
                        CardState::Done
                    } else if bot {
                        CardState::Blocked
                    } else {
                        CardState::Stopped
                    };
                    c.step = if ok {
                        "Done".into()
                    } else if bot {
                        "Bot check — click to handle".into()
                    } else {
                        "Stopped".into()
                    };
                    c.answer = Some(answer);
                    c.sources = sources;
                    true
                } else {
                    false
                }
            }
        }
    }

    pub fn mark_stopped(&mut self, id: &str) {
        if let Some(c) = self.cards.iter_mut().find(|c| c.id == id) {
            c.state = CardState::Stopped;
            c.step = "Stopped".into();
        }
    }

    /// The task is over without a last word (stopped, or it crashed): its card never stays "running".
    pub fn ended(&mut self, id: &str) {
        if self.get(id).is_some_and(|c| matches!(c.state, CardState::Waiting | CardState::Running | CardState::PausedForUser)) {
            self.mark_stopped(id);
        }
    }

    pub fn dismiss(&mut self, id: &str) {
        self.cards.retain(|c| c.id != id);
    }

    /// Compute stacked card rectangles in the lower-right corner of `screen = [x, y, w, h]`.
    /// Coordinates use top-left origin (`y` increases downward, matching egui / Windows / Linux).
    pub fn layout_rects(&self, screen: [f32; 4], card_w: f32, card_h: impl Fn(&LiveCard) -> f32, margin: f32, gap: f32) -> Vec<(String, [f32; 4])> {
        let [sx, sy, sw, sh] = screen;
        let x = (sx + sw - card_w - margin).max(sx + margin);
        let mut bottom = sy + sh - margin;
        let mut out = Vec::with_capacity(self.cards.len());
        for c in &self.cards {
            let card_h = card_h(c);
            let y = bottom - card_h;
            if y < sy + margin {
                break;
            }
            out.push((c.id.clone(), [x, y, card_w, card_h]));
            bottom = y - gap;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wire_events_and_tracks_lifecycle_with_sources() {
        let mut deck = CardDeck::default();
        deck.add_waiting("t001".into(), "Compare laptops".into());
        assert_eq!(deck.get("t001").unwrap().state, CardState::Waiting);

        let start = parse_wire("\u{1}bg start {\"id\":\"t001\",\"title\":\"Compare laptops\",\"step\":\"Opening reviews\"}").unwrap();
        assert!(deck.apply(start, 1000));
        assert_eq!(deck.get("t001").unwrap().state, CardState::Running);

        let frame1 = crate::capture::shot::base64(&[1, 2, 3, 4]);
        let upd1 = parse_wire(&format!(
            "\u{1}bg update {{\"id\":\"t001\",\"step\":\"Reading specs\",\"url\":\"https://a.example.org\",\"frame\":\"{frame1}\"}}"
        )).unwrap();
        assert!(deck.apply(upd1, 1100));
        assert_eq!(deck.get("t001").unwrap().frame_jpeg.as_deref(), Some(&[1, 2, 3, 4][..]));

        // Identical frame when page is still: ignored (returns false).
        let upd_same = parse_wire(&format!(
            "\u{1}bg update {{\"id\":\"t001\",\"step\":\"Reading specs\",\"url\":\"https://a.example.org\",\"frame\":\"{frame1}\"}}"
        )).unwrap();
        assert!(!deck.apply(upd_same, 2000));

        // Changed frame too soon (< MIN_FRAME_INTERVAL_MS): throttled.
        let frame2 = crate::capture::shot::base64(&[5, 6, 7, 8]);
        let upd_fast = parse_wire(&format!(
            "\u{1}bg update {{\"id\":\"t001\",\"step\":\"Reading specs\",\"url\":\"https://a.example.org\",\"frame\":\"{frame2}\"}}"
        )).unwrap();
        assert!(!deck.apply(upd_fast, 1200));
        assert_eq!(deck.get("t001").unwrap().frame_jpeg.as_deref(), Some(&[1, 2, 3, 4][..]));

        // Changed frame after interval: accepted.
        let upd_next = parse_wire(&format!(
            "\u{1}bg update {{\"id\":\"t001\",\"step\":\"Comparing battery\",\"url\":\"https://b.example.org\",\"frame\":\"{frame2}\"}}"
        )).unwrap();
        assert!(deck.apply(upd_next, 1600));
        assert_eq!(deck.get("t001").unwrap().frame_jpeg.as_deref(), Some(&[5, 6, 7, 8][..]));

        // Takeover pause & giveback resume.
        let paused = parse_wire("\u{1}bg paused {\"id\":\"t001\",\"url\":\"https://b.example.org\"}").unwrap();
        assert!(deck.apply(paused, 2000));
        assert_eq!(deck.get("t001").unwrap().state, CardState::PausedForUser);
        let resumed = parse_wire("\u{1}bg resumed {\"id\":\"t001\"}").unwrap();
        assert!(deck.apply(resumed, 2500));
        assert_eq!(deck.get("t001").unwrap().state, CardState::Running);

        // Completion with answer and source URLs.
        let done = parse_wire("\u{1}bg done {\"id\":\"t001\",\"ok\":true,\"answer\":\"Model B lasts longest.\",\"sources\":[\"https://a.example.org\",\"https://b.example.org\"]}").unwrap();
        assert!(deck.apply(done, 3000));
        let card = deck.get("t001").unwrap();
        assert_eq!(card.state, CardState::Done);
        assert_eq!(card.answer.as_deref(), Some("Model B lasts longest."));
        assert_eq!(card.sources, vec!["https://a.example.org", "https://b.example.org"]);

        deck.dismiss("t001");
        assert!(deck.cards.is_empty());
    }

    #[test]
    fn stacks_multiple_cards_in_lower_right_corner_without_overlap() {
        let mut deck = CardDeck::default();
        for i in 1..=3 {
            deck.apply(CardEvent::Start { id: format!("t00{i}"), title: format!("Task {i}"), step: "Working".into() }, 1000);
        }
        let rects = deck.layout_rects([0.0, 0.0, 1440.0, 900.0], 260.0, |_| 150.0, 16.0, 10.0);
        assert_eq!(rects.len(), 3);
        // Bottom card at lower-right corner.
        assert_eq!(rects[0].1, [1440.0 - 260.0 - 16.0, 900.0 - 16.0 - 150.0, 260.0, 150.0]);
        // Second card sits cleanly above the first by gap = 10.
        assert_eq!(rects[1].1[1] + rects[1].1[3] + 10.0, rects[0].1[1]);
        // Third card sits cleanly above the second.
        assert_eq!(rects[2].1[1] + rects[2].1[3] + 10.0, rects[1].1[1]);
    }

    #[test]
    fn queued_background_task_gets_waiting_card() {
        let mut tasks = super::super::tasks::Tasks::default();
        for i in 1..=super::super::tasks::MAX_RUNNING {
            tasks.start_task(&format!("task {i}"), false);
        }
        tasks.start_task("open notes", false);
        tasks.start_task("compare laptops in the background", false);

        let mut deck = CardDeck::default();
        deck.sync_waiting(&tasks);
        assert_eq!(deck.cards.len(), 1);
        assert_eq!(deck.cards[0].state, CardState::Waiting);
        assert_eq!(deck.cards[0].step, "Waiting in line…");
    }
}
