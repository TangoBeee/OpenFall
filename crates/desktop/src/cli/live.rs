use crate::{cli::desktop, voice::realtime, ui::show, mcp, engine::session::Session};
#[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
use crate::voice::mic;
use std::{io::{self, BufRead}, sync::{atomic::Ordering::SeqCst, Arc}, thread};

/// Live voice session. stdin carries JSON lines: {"audio": base64 PCM16 24 kHz mono}
/// or {"text": "typed request"}. Closing stdin ends the session.
pub(crate) fn live(provider: String, model: String, demo: bool, events: bool, mic: bool) -> Result<(), String> {
    if !crate::providers::models::is_live(&provider) {
        return Err(format!("Unknown live voice provider: {provider}. Use realtime or gemini-live."));
    }
    let gate = Arc::new(mcp::Control::default());
    let mut session = Session::new(desktop(demo), demo);
    session.yield_to_user = false; // the person is talking to it; speech interrupts instead
    if !demo { session.instructions = crate::agent::instructions::load(); }
    let _ = session.attach(None, gate.as_ref());
    let mut rt = realtime::Realtime::start_voice_provider(&provider, &model, &session.instructions, gate.as_ref())?;
    let sink = rt.sink();
    // Kept alive for the whole session; dropping it stops the microphone.
    #[cfg(all(feature = "mic", not(any(target_os = "macos", target_os = "android"))))]
    let _mic = if mic { Some(mic::start(rt.sink())?) } else { None };
    #[cfg(not(all(feature = "mic", not(any(target_os = "macos", target_os = "android")))))]
    if mic {
        return Err(if cfg!(target_os = "macos") {
            "On macOS the menu bar app captures the microphone: click its mic button.".into()
        } else {
            "This build has no microphone support.".into()
        });
    }
    let (tx, typed) = std::sync::mpsc::channel();
    let watcher = gate.clone();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(|l| l.ok()) {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            if let Some(a) = v["audio"].as_str() {
                if sink.append(a).is_err() {
                    break;
                }
            } else if let Some(t) = v["text"].as_str() {
                let _ = tx.send(t.to_owned());
            }
        }
        watcher.closed.store(true, SeqCst);
    });
    session.show = show::Show::start();
    session.show.mirror = events;
    // All that is said in the room is heard here, so none of it is written down: only the steps are.
    crate::agent::diary::begin(&session, crate::agent::memory::Memory::load().off, "live voice", "(a conversation: its words are not kept)", false);
    let result = realtime::live(&mut session, gate.as_ref(), &mut rt, typed);
    crate::agent::diary::end(&result.clone().map(|_| crate::agent::Outcome { message: "over".into(), ok: true }), false);
    match result {
        Err(e) if !e.starts_with("Cancelled") => Err(e),
        _ => Ok(()),
    }
}
