use crate::record_words::{candidate, read, Command};

pub fn interpret(text: &str, provider: &str, model: &str) -> Result<String, String> {
    if !candidate(text) {
        return Err("No recording request.".into());
    }
    let gate = crate::mcp::Control::default();
    let mut model=crate::providers::connect(provider,model,
        "Only direct screen video requests. Reply exactly stop or start screen N or start window N (N seconds, default 600), otherwise no. No scheduled requests.",&gate)?;
    let reply = model.turn(text, &gate, &mut |_| true)?;
    normalize(text, &reply).ok_or_else(|| "I couldn’t tell what to record.".into())
}

fn normalize(text: &str, reply: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let words: Vec<_> = lower.split_whitespace().collect();
    if words.contains(&"stop") || words.contains(&"end") {
        return (reply.trim() == "stop").then(|| "stop recording".into());
    }
    let parts: Vec<_> = reply.split_whitespace().collect();
    let ["start", target, time] = parts.as_slice() else { return None };
    let target = match *target {
        "window" if lower.contains("window") => "this window",
        "screen" if !lower.contains("window") => "my screen",
        _ => return None,
    };
    let mic =
        if !lower.contains("without") && ["voice", "mic"].iter().any(|s| lower.contains(s)) { " with my voice" } else { "" };
    let command = format!("record {target} for {} seconds{mic}", time.parse::<u32>().ok()?);
    matches!(read(&command), Some(Command::Start { .. } | Command::BadLength)).then_some(command)
}

#[test]
fn recording_intent() {
    for s in [
        "record my screen?",
        "record my screen\nwith my voice",
        "do not record my screen",
        "record my screen tomorrow",
        "type record this window",
        "record my screen at 8",
        "record my screen resolution",
    ] {
        assert!(!candidate(s));
    }
    assert!(candidate("could you film the active window for half a minute?"));
    assert_eq!(normalize("film this window", "start screen 30"), None);
    assert_eq!(normalize("stop my recording", "start screen 30"), None);
    assert_eq!(normalize("film this window", "start window 30").unwrap(), "record this window for 30 seconds");
}
