use crate::{agent::memory::Memory, engine::session::Result};

/// `openfall later [show|list|take|cancel <n>]`: what waits for its time. The bar asks with `take` for what
/// is due, which then waits no more.
pub fn later(args: &[String]) -> Result<()> {
    use crate::agent::later::Later;
    let (mut l, now) = (Later::load(), chrono::Local::now());
    let row = |t: &crate::agent::later::Task| serde_json::json!({ "id": t.id, "at": t.at, "when": t.label(now), "event": t.event, "paused": t.paused, "text": t.text, "remind": t.remind, "late": if t.job { 0 } else { (now.timestamp() - t.at).max(0) }, "job": t.job, "place": t.place });
    match (args.first().map(String::as_str), args.get(1)) {
        (None | Some("show"), _) => println!("{}", l.show(now)),
        (Some("list"), _) => println!("{}", serde_json::Value::from(l.all().iter().map(row).collect::<Vec<_>>())),
        (Some("timers"), _) => println!("{}", serde_json::Value::from(l.all().iter().filter(|t| t.timer() || t.spoken_window_watch()).map(row).collect::<Vec<_>>())),
        (Some("timer"), _) => if let Some(t) = l.take_timer(now) { println!("{}", row(&t)) },
        (Some("resume"), _) => { l.resume(now)?; println!("Ready"); }
        (Some("event"), Some(id)) => if let Some(t) = l.claim_due(now, Some(id.parse().map_err(|_| "Invalid task")?)) { println!("{}", row(&t)) },
        #[cfg(target_os = "android")]
        (Some("judge"), Some(provider)) => println!("{}", judge(provider, args.get(2).map_or("", String::as_str))?),
        #[cfg(target_os = "android")]
        (Some("phone-due"), _) => println!("{}", phone_due(&mut l, now)),
        #[cfg(target_os = "android")]
        (Some("phone-remind"), _) => println!("{}", phone_remind(&mut l, now)),
        (Some("take"), _) => if let Some(t) = l.take(now) { println!("{}", row(&t)) },
        (Some("rest"), _) => crate::agent::job::stopped(),
        (Some("watch"), Some(id)) => watch_task(id, &args[2..])?,
        (Some("cancel"), Some(id)) => println!("{}", if l.cancel(id.parse().map_err(|_| "later cancel <number>")?) { "Cancelled." } else { "Nothing like that is waiting." }),
        _ => return Err("later show | list | take | watch <number> | cancel <number>".into()),
    }
    Ok(())
}

#[cfg(target_os = "android")]
fn judge(provider: &str, model: &str) -> Result<serde_json::Value> {
    use {crate::agent::later::window_watch as watch, std::io::Read};
    let mut input = String::new();
    std::io::stdin().take(65536).read_to_string(&mut input).map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&input).map_err(|e| e.to_string())?;
    let rows: Vec<String> = v["rows"].as_array().into_iter().flatten().filter_map(|r| r.as_str().map(str::to_owned)).collect();
    let gate = crate::mcp::Control::default();
    let mut model = crate::providers::brief(provider, model, watch::WATCH_SYSTEM, &gate)?;
    let (yes, note) = watch::judge(model.as_mut(), &gate, v["condition"].as_str().unwrap_or_default(), &rows, v["previous"].as_str())?;
    Ok(serde_json::json!({ "yes": yes, "note": note }))
}

#[cfg(any(test, target_os = "android"))]
fn phone_due(later: &mut crate::agent::later::Later, now: chrono::DateTime<chrono::Local>) -> serde_json::Value {
    use crate::agent::later::{BeginAction, begin_action};
    use serde_json::json;
    let Some(at) = later.next_timed() else { return json!({}); };
    if at > now.timestamp() {
        let mut out = json!({ "at": at });
        if let Some(r) = later.next_reminder() { out["remind_at"] = json!(r); }
        return out;
    }
    let Some(task) = later.take(now) else { return json!({ "at": now.timestamp() + 2 }); };
    let mut out = match begin_action(&task, &task.label(now), now.timestamp().saturating_sub(task.at).max(0), false, true, None) {
        BeginAction::Remind(message) | BeginAction::Refuse(message) => json!({ "message": message }),
        BeginAction::AskLate { text, question } => json!({ "text": text, "question": question }),
        BeginAction::Run { text, place, .. } => json!({ "text": text, "place": place, "job": task.job }),
    };
    if let Some(r) = later.next_reminder() { out["remind_at"] = json!(r); }
    out
}

#[cfg(any(test, target_os = "android"))]
fn phone_remind(later: &mut crate::agent::later::Later, now: chrono::DateTime<chrono::Local>) -> serde_json::Value {
    use serde_json::json;
    let Some(at) = later.next_reminder() else { return json!({}); };
    if at > now.timestamp() { return json!({ "at": at }); }
    let Some(task) = later.take_reminder(now) else { return json!({}); };
    let mut out = json!({ "message": format!("⏰ {}", task.text) });
    if let Some(next) = later.next_reminder() { out["next"] = json!(next); }
    out
}

#[test]
fn phone_remind_claims_only_due_reminders() {
    use crate::agent::later::{Later, plan};
    use chrono::{Duration, Local};
    let now = Local::now();
    let dir = tempfile::tempdir().unwrap();
    let mut later = Later::at(dir.path().join("later.json"));
    later.keep(plan("in 5 minutes open Slate", now).unwrap(), None, now).unwrap();
    later.keep(plan("remind me in 5 minutes to drink water", now).unwrap(), None, now).unwrap();
    let soon = phone_remind(&mut later, now);
    assert_eq!(soon["at"].as_i64(), Some(now.timestamp() + 300));
    let due = now + Duration::minutes(5);
    let fired = phone_remind(&mut later, due);
    assert_eq!(fired["message"], "⏰ drink water");
    assert!(fired.get("next").is_none());
    // The non-reminder action is still waiting for an unlocked session.
    assert_eq!(phone_due(&mut later, due)["text"], "open Slate");
}

#[test]
fn phone_due_uses_the_engine_schedule_and_claims_only_once() {
    use crate::agent::later::{Later, plan};
    use chrono::{Duration, Local};
    let now = Local::now();
    // A private, isolated store with the same claim and recurrence behavior as the app.
    let dir = tempfile::tempdir().unwrap();
    let mut later = Later::at(dir.path().join("later.json"));
    later.keep(plan("remind me in 5 minutes to stretch", now).unwrap(), None, now).unwrap();
    let at = phone_due(&mut later, now)["at"].as_i64().unwrap();
    assert_eq!(at, now.timestamp() + 300);
    let due = now + Duration::minutes(5);
    assert_eq!(phone_due(&mut later, due)["message"], "⏰ stretch");
    assert_eq!(phone_due(&mut later, due), serde_json::json!({}));
    later.keep(plan("every 5 minutes open Quill", now).unwrap(), None, now).unwrap();
    assert_eq!(phone_due(&mut later, due)["text"], "open Quill");
    assert!(phone_due(&mut later, due)["at"].as_i64().unwrap() > due.timestamp());
    later.keep(plan("in 5 minutes open Slate", now).unwrap(), None, now).unwrap();
    assert!(phone_due(&mut later, due + Duration::hours(1))["question"].is_string());
}

/// `openfall later watch <task id> [--provider P] [--model M]`: watch one window task and print one outcome line.
fn watch_task(id_str: &str, args: &[String]) -> Result<()> {
    use crate::agent::later::{Later, WatchOutcome};
    use std::io::BufRead;
    use std::sync::{Arc, atomic::Ordering::SeqCst};
    let id: u64 = id_str.parse().map_err(|_| "later watch <number>")?;
    let later = Later::load();
    let Some(task) = later.all().iter().find(|t| t.id == id && !t.paused) else {
        println!("closed");
        return Ok(());
    };
    let Some(ev) = task.event.as_ref().filter(|e| e.is_window()) else {
        println!("refused Not a window watch.");
        return Ok(());
    };
    let Some(target) = crate::agent::later::WatchTarget::from_task(task) else {
        println!("refused That watch has no fixed window.");
        return Ok(());
    };
    let provider = crate::flag(args, "--provider").unwrap_or_else(|| "codex".into());
    let model_name = crate::flag(args, "--model").unwrap_or_default();
    let gate = Arc::new(crate::mcp::Control::default());
    let stdin_gate = gate.clone();
    std::thread::spawn(move || {
        let mut line = String::new();
        let mut input = std::io::stdin().lock();
        loop {
            line.clear();
            match input.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if crate::agent::words::is_stop(line.trim()) => break,
                Ok(_) => {}
            }
        }
        stdin_gate.closed.store(true, SeqCst);
    });
    let mut session = crate::engine::session::Session::new(crate::cli::desktop(false), false);
    let mut model = crate::providers::brief(&provider, &model_name, crate::agent::later::WATCH_SYSTEM, gate.as_ref())?;
    let outcome = crate::agent::later::watch_live(&mut session, model.as_mut(), gate.as_ref(), &target, &ev.words, ev.repeated())?;
    match outcome {
        WatchOutcome::Matched(_) => println!("matched"),
        WatchOutcome::Closed => println!("closed"),
        WatchOutcome::Expired => println!("expired"),
        WatchOutcome::Refused(why) => println!("refused {}", why.replace(['\r', '\n'], " ").trim()),
        WatchOutcome::Stopped => {}
    }
    Ok(())
}

/// `openfall log [<number>|all|clear]`: what was done for the last tasks, the newest at the end.
pub fn log(args: &[String]) -> Result<()> {
    use crate::agent::diary;
    match args.first().map(String::as_str) {
        None => println!("{}", if Memory::load().off { "The log is off, as the memory is.".into() } else { diary::show(10) }),
        Some("all") => println!("{}", diary::show(usize::MAX)),
        Some("clear") => { diary::clear(); println!("Cleared.") }
        Some(n) => println!("{}", diary::show(n.parse().map_err(|_| "log <number> | all | clear")?)),
    }
    Ok(())
}

/// `openfall memory [show|forget|on|off|facts|forget-fact <text>|shortcuts|forget-shortcut <phrase>]`
pub fn command(args: &[String]) -> Result<()> {
    let mut m = Memory::load();
    match args.first().map(String::as_str) {
        None | Some("show") => println!("{}", m.show()),
        Some("forget") => { m.clear(); crate::agent::diary::clear(); println!("Forgotten.") }
        Some("on") => { m.turn(true); println!("on") }
        Some("off") => { m.turn(false); crate::agent::diary::clear(); println!("off") }
        Some("state") => println!("{}", if m.off { "off" } else { "on" }),
        Some("facts") => println!("{}", serde_json::to_string(&m.all_facts()).map_err(|e| e.to_string())?),
        Some("forget-fact") => {
            let fact = if args.len() == 1 {
                use std::io::Read;
                let mut buf = String::new();
                std::io::stdin().lock().take(16384).read_to_string(&mut buf).map_err(|_| "Cannot read the remembered item.")?;
                buf
            } else { args[1..].join(" ") };
            if fact.trim().is_empty() { return Err("memory forget-fact <text>".into()); }
            if m.forget_fact(&fact) { println!("Forgotten."); } else { return Err("Nothing like that is remembered.".into()); }
        }
        Some("shortcuts") => println!("{}", serde_json::to_string(m.shortcuts()).map_err(|e| e.to_string())?),
        Some("shortcut-phrases") => {
            let keys: Vec<_> = m.shortcuts().iter().filter(|_| !m.off)
                .map(|s| crate::agent::memory::shortcut_key(&s.phrase)).collect();
            println!("{}", serde_json::to_string(&keys).map_err(|e| e.to_string())?);
        }
        Some("forget-shortcut") => {
            let phrase = if args.len() == 1 {
                use std::io::BufRead;
                let mut phrase = String::new();
                std::io::stdin().lock().read_line(&mut phrase).map_err(|_| "Cannot read the shortcut phrase.")?;
                phrase
            } else { args[1..].join(" ") };
            if phrase.trim().is_empty() { return Err("memory forget-shortcut <phrase>".into()); }
            if m.forget_shortcut(&phrase) { println!("Forgotten."); } else { return Err("No shortcut with that phrase.".into()); }
        }
        _ => return Err("memory show | forget | on | off | facts | forget-fact <text> | shortcuts | forget-shortcut <phrase>".into()),
    }
    Ok(())
}

/// `openfall instructions [show|set|clear]`: standing instructions in a private file beside memory.json.
pub fn instructions(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        None | Some("show") => println!("{}", crate::agent::instructions::load()),
        Some("clear") => {
            crate::agent::instructions::save("").map_err(|e| e.to_string())?;
            println!("Cleared.");
        }
        Some("set") => {
            use std::io::Read;
            let mut text = String::new();
            std::io::stdin().lock().take(16384).read_to_string(&mut text).map_err(|_| "Cannot read instructions.")?;
            let saved = crate::agent::instructions::save(&text).map_err(|e| e.to_string())?;
            println!("{saved}");
        }
        _ => return Err("instructions show | set | clear".into()),
    }
    Ok(())
}

/// `openfall look [show|set <color> <size> <speed>]`: cursor & drawing appearance.
pub fn look(args: &[String]) -> Result<()> {
    use crate::ui::look::{Color, CursorSpeed, Look, WordSize};
    let mut current = Look::load();
    match args.first().map(String::as_str) {
        None | Some("show") => println!("{}", serde_json::to_string(&current).map_err(|e| e.to_string())?),
        Some("set") => {
            if let Some(c) = args.get(1).and_then(|s| Color::parse(s)) { current.color = c; }
            if let Some(s) = args.get(2).and_then(|s| WordSize::parse(s)) { current.size = s; }
            if let Some(sp) = args.get(3).and_then(|s| CursorSpeed::parse(s)) { current.speed = sp; }
            current.save().map_err(|e| e.to_string())?;
            println!("{}", serde_json::to_string(&current).map_err(|e| e.to_string())?);
        }
        _ => return Err("look show | set <color> <size> <speed>".into()),
    }
    Ok(())
}

const MODE_FILE: &str = "run-mode";

pub fn load_mode_in(dir: &std::path::Path) -> crate::engine::session::Mode {
    use crate::engine::session::Mode;
    match std::fs::read_to_string(dir.join(MODE_FILE)).ok().as_deref().map(str::trim) {
        Some("dry-run" | "preview") => Mode::DryRun,
        Some("guide") => Mode::Guide,
        _ => Mode::Run,
    }
}

pub fn save_mode_in(dir: &std::path::Path, mode: crate::engine::session::Mode) -> std::io::Result<()> {
    use crate::engine::session::Mode;
    let path = dir.join(MODE_FILE);
    match mode {
        Mode::Run => match std::fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
        Mode::DryRun | Mode::Guide => {
            std::fs::create_dir_all(dir)?;
            let next = dir.join(format!(".{MODE_FILE}-{}", std::process::id()));
            std::fs::write(&next, if mode == Mode::DryRun { "dry-run" } else { "guide" })?;
            std::fs::rename(next, path)
        }
    }
}

pub fn load_bar_mode() -> crate::engine::session::Mode {
    crate::providers::config_dir().map(|d| load_mode_in(&d)).unwrap_or(crate::engine::session::Mode::Run)
}

pub fn save_bar_mode(mode: crate::engine::session::Mode) -> std::io::Result<()> {
    let dir = crate::providers::config_dir().ok_or_else(|| std::io::Error::other("No settings directory"))?;
    save_mode_in(&dir, mode)
}

/// `openfall mode [run|preview|guide]`: bar preview / guided mode setting.
pub fn mode(args: &[String]) -> Result<()> {
    use crate::engine::session::Mode;
    let label = |m: Mode| match m { Mode::Run => "run", Mode::DryRun => "preview", Mode::Guide => "guide" };
    match args.first().map(String::as_str) {
        None | Some("show") => println!("{}", label(load_bar_mode())),
        Some("run" | "off") => { save_bar_mode(Mode::Run).map_err(|e| e.to_string())?; println!("run"); }
        Some("preview" | "dry-run") => { save_bar_mode(Mode::DryRun).map_err(|e| e.to_string())?; println!("preview"); }
        Some("guide") => { save_bar_mode(Mode::Guide).map_err(|e| e.to_string())?; println!("guide"); }
        _ => return Err("mode [run|preview|guide]".into()),
    }
    Ok(())
}

/// Hidden `openfall --menu-state`: print everything the macOS menu needs in one JSON object.
/// If any one part fails, that part is empty and the others are still returned.
pub fn menu_state() -> Result<()> {
    let dir = crate::providers::config_dir();
    println!("{}", menu_state_in(dir.as_deref()));
    Ok(())
}

/// Hidden `openfall --overview [task]`: what the window shows of the last tasks and of what they cost, or all of one task.
pub fn overview(task: Option<&str>) {
    use crate::agent::diary;
    match task {
        Some(name) => println!("{}", diary::one(name)),
        None => println!("{}", serde_json::json!({ "tasks": diary::overview(), "days": crate::providers::usage::by_day(14) })),
    }
}

fn menu_state_in(dir: Option<&std::path::Path>) -> serde_json::Value {
    use crate::engine::session::Mode;
    let mode_str = match dir.map(load_mode_in).unwrap_or(Mode::Run) {
        Mode::Run => "run",
        Mode::DryRun => "preview",
        Mode::Guide => "guide",
    };
    let notes = dir
        .map(|d| crate::agent::app_notes::list_at(&d.join("notes.json")))
        .unwrap_or_default();
    let workflows: Vec<_> = dir
        .map(|d| crate::cli::workflow::list_at(&d.join("workflows")))
        .unwrap_or_default()
        .into_iter()
        .map(|(name, params)| serde_json::json!({ "name": name, "params": params }))
        .collect();
    let memory = !Memory::load().off;
    let spending = crate::providers::limit::summary();
    #[cfg(feature = "realtime")]
    let extension = crate::browser::bridge::state_dir()
        .ok()
        .map(|d| match crate::browser::bridge::status(&d) {
            crate::browser::bridge::Status::Off => "off",
            crate::browser::bridge::Status::WaitingPair => "on (waiting for pairing)",
            crate::browser::bridge::Status::Paired { connected: true } => "on (connected)",
            crate::browser::bridge::Status::Paired { connected: false } => "on (paired)",
        })
        .unwrap_or("off");
    #[cfg(not(feature = "realtime"))]
    let extension = "off";
    let tools_cfg = dir
        .map(|d| d.join("tools.json"))
        .or_else(crate::mcp::client::config::config_path)
        .and_then(|p| crate::mcp::client::config::ToolsConfig::load(&p).ok())
        .unwrap_or_default();
    let tool_rows: Vec<_> = tools_cfg
        .servers
        .iter()
        .map(|s| {
            serde_json::json!({
                "name": s.name,
                "enabled": s.enabled,
                "read_only": s.read_only,
                "kind": if s.is_https() { "https" } else { "stdio" },
                "summary": s.summary,
            })
        })
        .collect();
    let routines: Vec<_> = dir
        .map(|d| crate::agent::watch::store::Store::in_dir(d.join("routines")))
        .and_then(|s| s.list().ok().map(|names| (s, names)))
        .map(|(store, names)| {
            names
                .into_iter()
                .filter_map(|name| {
                    let r = store.load(&name).ok()?;
                    Some(serde_json::json!({
                        "name": r.name,
                        "steps": r.steps.len(),
                        "params": r.params.iter().map(|p| &p.key).collect::<Vec<_>>(),
                    }))
                })
                .collect()
        })
        .unwrap_or_default();
    let (later_all, later_timers) = {
        let l = crate::agent::later::Later::load();
        let now = chrono::Local::now();
        let row = |t: &crate::agent::later::Task| {
            serde_json::json!({
                "id": t.id, "at": t.at, "when": t.label(now), "event": t.event,
                "paused": t.paused, "text": t.text, "remind": t.remind,
                "late": (now.timestamp() - t.at).max(0), "place": t.place
            })
        };
        let all: Vec<_> = l.all().iter().map(row).collect();
        let timers: Vec<_> = l.all().iter().filter(|t| t.timer() || t.spoken_window_watch()).map(row).collect();
        (all, timers)
    };
    serde_json::json!({
        "mode": mode_str,
        "notes": notes,
        "workflows": workflows,
        "memory": memory,
        "spending": spending,
        "extension": extension,
        "tools": { "enabled": tools_cfg.enabled, "servers": tool_rows },
        "routines": routines,
        "later_all": later_all,
        "later_timers": later_timers,
    })
}

#[test]
fn menu_state_returns_other_parts_when_one_file_is_damaged() {
    use crate::engine::session::Mode;
    let dir = tempfile::tempdir().unwrap();
    save_mode_in(dir.path(), Mode::Guide).unwrap();
    std::fs::write(dir.path().join("notes.json"), b"{\"mail\":\"archive\"}").unwrap();
    std::fs::write(dir.path().join("tools.json"), b"{corrupt").unwrap();
    let v = menu_state_in(Some(dir.path()));
    assert_eq!(v["mode"], "guide");
    assert_eq!(v["notes"]["mail"], "archive");
    assert_eq!(v["tools"]["enabled"], false);
    assert_eq!(v["tools"]["servers"], serde_json::json!([]));
    assert!(v["workflows"].is_array());
    assert!(v["routines"].is_array());
}

#[test]
fn bar_run_mode_roundtrips_and_recovers_from_corrupt_file() {
    use crate::engine::session::Mode;
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(load_mode_in(dir.path()), Mode::Run);
    save_mode_in(dir.path(), Mode::DryRun).unwrap();
    assert_eq!(load_mode_in(dir.path()), Mode::DryRun);
    save_mode_in(dir.path(), Mode::Guide).unwrap();
    assert_eq!(load_mode_in(dir.path()), Mode::Guide);
    std::fs::write(dir.path().join(MODE_FILE), b"corrupt\0junk").unwrap();
    assert_eq!(load_mode_in(dir.path()), Mode::Run);
    save_mode_in(dir.path(), Mode::Run).unwrap();
    assert_eq!(load_mode_in(dir.path()), Mode::Run);
}
