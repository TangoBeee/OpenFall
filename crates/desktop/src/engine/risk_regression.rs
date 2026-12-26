use crate::engine::risk::{assess, gesture_risk, instructive, Gesture, Risk};
use crate::engine::session::{Node, Op};
use std::time::{Duration, Instant};

#[derive(serde::Deserialize)]
struct Cases {
    action: String,
    #[serde(default)]
    context: String,
    expect: String,
    inputs: Vec<String>,
}

#[test]
fn replay() {
    let groups: Vec<Cases> = serde_json::from_str(include_str!("risk_cases.json")).unwrap();
    let (mut count, mut wrong) = (0, vec![]);
    let long = "x".repeat(10_000);
    for Cases { action, context, expect, inputs } in groups {
        for input in inputs {
            count += 1;
            // Expand before timing and bypass Node::new's display clipping.
            let text = input.replace("{10k}", &long);
            let mut node = Node::new("target", "button", "", "");
            node.name = text.clone();
            let mut screen = Vec::new();
            let op = match action.as_str() {
                "click" => Op::Click,
                "link" => {
                    node.role = "link".into();
                    Op::Click
                }
                "dialog" => {
                    screen.push(Node::new("body", "text", &context, ""));
                    Op::Click
                }
                "field" => {
                    node.role = "textfield".into();
                    Op::Fill("sample".into())
                }
                "role" => {
                    node.role = text.clone();
                    node.name.clear();
                    Op::Type("sample".into())
                }
                "key" => Op::Key(text.clone()),
                "type" => Op::Type(text.clone()),
                "screen" => {
                    node.name = "Next".into();
                    Op::Click
                }
                _ => panic!("unknown action"),
            };
            let target = (!matches!(action.as_str(), "type" | "key")).then_some(&node);
            // A descheduled test thread can miss the budget even on a short label.
            for attempt in 1..=3 {
                let start = Instant::now();
                let flagged = action == "screen" && instructive(&text);
                let decision = assess(&op, target, &screen, &context, flagged);
                let elapsed = start.elapsed();
                let actual = match decision {
                    Risk::Safe => "safe",
                    Risk::Ask(_) => "ask",
                    Risk::Block(_) => "block",
                };
                if actual != expect { wrong.push(format!("{action} {context:?} {:?} is {actual}", input)); break; }
                // Built for tests it is many times slower than what people get.
                if elapsed <= Duration::from_millis(if cfg!(debug_assertions) { 50 } else { 5 }) {
                    break;
                }
                assert!(attempt < 3, "case {count} ({action}) took {elapsed:?}");
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(count >= 300);
}

#[test]
fn gestures_preserve_click_warnings() {
    for gesture in [Gesture::Drag, Gesture::RightClick, Gesture::DoubleClick] {
        for label in ["Delete", "Pаy", "javascript:void(0)"] {
            assert!(matches!(gesture_risk(gesture, "Preview — Chess", label, "", ""), Risk::Ask(_)));
        }
    }
    for label in ["Notes", ""] { assert_eq!(gesture_risk(Gesture::RightClick, "Finder", label, "", ""), Risk::Safe); }
}

#[test]
fn a_double_click_opens_a_document_and_asks_for_a_program() {
    let opens = |app: &str, label: &str, request: &str| gesture_risk(Gesture::DoubleClick, app, label, "", request) == Risk::Safe;
    for label in ["Report 2026.pdf", "Taxes", "photo.HEIC", "notes.final.txt", "Budget.xlsx 24 KB"] { assert!(opens("Finder — Downloads", label, "find my report"), "{label}"); }
    for label in ["setup.exe", "Zoom.pkg", "run.command", "invoice.pdf.app", "Budget.xlsm", "link.webloc", ""] {
        assert!(!opens("Finder — Downloads", label, "open the invoice") && !opens("Windows Explorer", label, "") && !opens("", label, ""), "{label}");
    }
    assert!(opens("Finder — Applications", "Zoom.app", "open zoom"));
    // A word in a text, a cell, a tile.
    for app in ["TextEdit — Notes", "Firefox — Sudoku", "Firefox — My Drive - Google Drive", "Microsoft Excel — Budget"] { assert!(opens(app, "", "") && opens(app, "setup.sh", "")); }
}

#[test]
fn link_warning_does_not_echo_the_destination() {
    let link = Node::new("link", "link", "Read more", "https://user:placeholder@example.org");
    let Risk::Ask(reason) = assess(&Op::Click, Some(&link), &[], "", false) else {
        panic!("expected a warning");
    };
    assert!(!reason.contains("placeholder"));
}

#[test]
fn a_drag_runs_where_it_moves_nothing_of_value() {
    let drag = |app: &str, from: &str, to: &str, request: &str| gesture_risk(Gesture::Drag, app, from, to, request) == Risk::Safe;
    assert!(drag("Firefox — Play Chess Online vs Computer - Chess.com", "move white pawn from e2 to e4", "", ""));
    for app in ["Google Chrome — Price filter", "Preview — Chess", "Freeform", "Firefox — Budget - Google Docs"] { assert!(drag(app, "slider", "", ""), "{app}"); }
    for (app, label) in [("Finder — Downloads", "report"), ("Firefox — My Drive - Google Drive", "report"), ("Firefox — Inbox (3)", ""), ("Firefox", "pawn"), ("", "pawn"), ("Mail", "letter"),
        ("Google Chrome — Sprint 5 | Trello", "card"), ("Firefox — Puzzle", "to trash")] {
        assert!(!drag(app, label, "", "") && !drag(app, label, "Taxes", "tidy up"), "{app} {label}");
    }
    // The person said what goes where.
    assert!(drag("Finder — Downloads", "Report 2026.pdf", "Taxes", "move report 2026 to the taxes folder"));
    assert!(drag("Finder — Downloads", "a.pdf", "Taxes", "put all pdf files into Taxes"));
    assert!(drag("Google Chrome — Sprint 5 | Trello", "Fix login", "To do", "drag fix login to to do"));
    for request in ["move report 2026", "move the invoice to taxes", "read report 2026 in taxes"] { assert!(!drag("Finder — Downloads", "Report 2026.pdf", "Taxes", request), "{request}"); }
}
