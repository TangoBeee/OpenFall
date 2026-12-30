#[derive(Debug, PartialEq)]
pub enum Command {
    Start { window: bool, seconds: u32, microphone: bool, task: Option<String> },
    Stop,
    BadLength,
}

fn amount(words: &[&str]) -> Option<u32> {
    if words.len() == 1 {
        if let Ok(n) = words[0].parse() {
            return Some(n);
        }
    }
    let mut total = 0;
    for word in words.iter().flat_map(|w| w.split('-')) {
        match word {
            "hundred" if (1..=6).contains(&total) => total *= 100,
            "and" if total >= 100 => (),
            _ => {
                let n="zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty thirty forty fifty sixty seventy eighty ninety"
                    .split_whitespace().position(|w| w==word)? as u32;
                let n = if n > 20 { (n - 18) * 10 } else { n };
                if n == 0 || total % 100 != 0 && !(total % 10 == 0 && total % 100 >= 20 && n < 10) {
                    return None;
                }
                total += n;
            }
        }
    }
    Some(total)
}

pub fn read(text: &str) -> Option<Command> {
    let text = text.trim().trim_end_matches(['.', '!']);
    if text.ends_with('?') || text.contains(['\n', '\r', '\x01']) {
        return None;
    }
    let original: Vec<_> = text.split_whitespace().collect();
    let lower = text.to_lowercase();
    let words: Vec<_> = lower.split_whitespace().collect();
    let mut rest = words.strip_prefix(&["please"]).unwrap_or(&words);
    if matches!(
        rest,
        ["stop" | "finish", "recording"] | ["stop" | "finish", "the", "recording"]
    ) {
        return Some(Command::Stop);
    }
    let mut window = false;
    rest = match rest {
        ["record", "this" | "the", "window", tail @ ..] => {
            window = true;
            tail
        }
        ["record", "my" | "the" | "this", "screen", tail @ ..] => tail,
        ["record", "while", "you", _, ..] => &rest[1..],
        _ => return None,
    };
    let (mut seconds, mut microphone, mut task) = (None, false, None);
    while !rest.is_empty() {
        rest = match rest {
            ["with", "my", "voice", tail @ ..] if !microphone => {
                microphone = true;
                tail
            }
            ["for", tail @ ..] if seconds.is_none() => {
                let i = tail.iter().position(|w| matches!(*w, "second" | "seconds" | "minute" | "minutes"))?;
                seconds = amount(&tail[..i]).and_then(|n| n.checked_mul(if tail[i].starts_with("min") { 60 } else { 1 }));
                if !matches!(seconds, Some(1..=600)) {
                    return Some(Command::BadLength);
                }
                &tail[i + 1..]
            }
            ["while", tail @ ..] if seconds.is_none() => {
                let n = tail.strip_prefix(&["you"]).unwrap_or(tail).len();
                if n == 0 {
                    return None;
                }
                task = Some(original[original.len() - n..].join(" "));
                break;
            }
            _ => return None,
        }
    }
    Some(Command::Start { window, seconds: seconds.unwrap_or(600), microphone, task })
}

// Swift owns both buffers. The normalized task is never longer than the input.
#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn openfall_record(text: *const std::ffi::c_char, out: *mut u8) -> i32 {
    let Ok(text) = unsafe { std::ffi::CStr::from_ptr(text) }.to_str() else { return 0 };
    match read(text) {
        None if candidate(text) => -3,
        None => 0,
        Some(Command::Stop) => -1,
        Some(Command::BadLength) => -2,
        Some(Command::Start { window, seconds, microphone, task }) => {
            if let Some(task) = task {
                unsafe { std::ptr::copy_nonoverlapping(task.as_ptr(), out, task.len()) }
            }
            seconds as i32 | (window as i32) << 10 | (microphone as i32) << 11
        }
    }
}

#[test]
fn recording_words() {
    use Command::*;
    let start = |window, seconds, microphone, task| Some(Start { window, seconds, microphone, task });
    assert_eq!(read("record my screen"), start(false, 600, false, None));
    assert_eq!(read("Please record this window for 20 seconds with my voice."), start(true, 20, true, None));
    assert_eq!(read("record this window for twenty seconds"), start(true, 20, false, None));
    for s in ["record my screen while you open Canvas", "record while you open Canvas"] {
        assert_eq!(read(s), start(false, 600, false, Some("open Canvas".into())));
    }
    assert_eq!(read("stop recording!"), Some(Stop));
    assert_eq!(read("finish recording"), Some(Stop));
    assert_eq!(read("finish the recording."), Some(Stop));
    assert_eq!(read("record this window for 0 seconds"), Some(BadLength));
    for s in [
        "record my screen?",
        "how do I record my screen",
        "remind me to record my screen",
        "type record my screen",
        "record my screen resolution",
        "play music in the background",
        "stop recording new entries",
        "it said record my screen",
        "record while you work?",
        "record my screen\nwith my voice",
        "record this song for 20 seconds",
    ] {
        assert_eq!(read(s), None);
    }
}

// Only a direct recording request can reach the one-step interpreter.
pub fn candidate(input: &str) -> bool {
    if input.contains(['\n', '\r', '\x01']) {
        return false;
    }
    let lower = input.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    if input.trim().ends_with('?') && !["can you ", "could you ", "would you "].iter().any(|prefix| lower.starts_with(prefix)) {
        return false;
    }
    let words: Vec<_> = lower.split_whitespace().collect();
    let words = words.strip_prefix(&["please"]).unwrap_or(&words);
    let words = match words {
        ["can" | "could" | "would", "you", tail @ ..] => tail,
        _ => words,
    };
    matches!(words, ["record" | "film" | "start" | "stop" | "end" | "begin" | "capture" | "make", ..])
        && words.iter().any(|w| matches!(*w, "record" | "recording" | "film" | "video" | "screencast"))
        && (words.iter().any(|w| matches!(*w, "window" | "screen" | "display" | "desktop" | "screencast"))
            || matches!(words, ["stop" | "end", ..]) && words.contains(&"recording"))
        && words.iter().all(|w| {
            matches!(
                *w,
                "record"
                    | "film"
                    | "start"
                    | "stop"
                    | "end"
                    | "begin"
                    | "capture"
                    | "make"
                    | "recording"
                    | "video"
                    | "screencast"
                    | "window"
                    | "screen"
                    | "display"
                    | "desktop"
                    | "this"
                    | "my"
                    | "the"
                    | "a"
                    | "an"
                    | "of"
                    | "current"
                    | "active"
                    | "whole"
                    | "entire"
                    | "please"
                    | "now"
                    | "for"
                    | "next"
                    | "with"
                    | "without"
                    | "voice"
                    | "microphone"
                    | "mic"
                    | "audio"
                    | "half"
                    | "quarter"
                    | "minute"
                    | "minutes"
                    | "second"
                    | "seconds"
                    | "min"
                    | "sec"
                    | "mins"
                    | "secs"
            ) || amount(&[w]).is_some()
        })
}
