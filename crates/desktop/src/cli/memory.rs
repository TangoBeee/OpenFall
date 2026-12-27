use crate::{agent::memory::Memory, engine::session::Result};

/// `openfall later [show|list|take|cancel <n>]`: what waits for its time. The bar asks with `take` for what
/// is due, which then waits no more.
pub fn later(args: &[String]) -> Result<()> {
    use crate::agent::later::Later;
    let (mut l, now) = (Later::load(), chrono::Local::now());
    let row = |t: &crate::agent::later::Task| serde_json::json!({ "id": t.id, "at": t.at, "when": t.label(now), "event": t.event, "paused": t.paused, "text": t.text, "remind": t.remind, "late": (now.timestamp() - t.at).max(0), "place": t.place });
    match (args.first().map(String::as_str), args.get(1)) {
        (None | Some("show"), _) => println!("{}", l.show(now)),
        (Some("list"), _) => println!("{}", serde_json::Value::from(l.all().iter().map(row).collect::<Vec<_>>())),
        (Some("timers"), _) => println!("{}", serde_json::Value::from(l.all().iter().filter(|t| t.timer()).map(row).collect::<Vec<_>>())),
        (Some("timer"), _) => if let Some(t) = l.take_timer(now) { println!("{}", row(&t)) },
        (Some("resume"), _) => { l.resume(now)?; println!("Ready"); }
        (Some("event"), Some(id)) => if let Some(t) = l.claim_due(now, Some(id.parse().map_err(|_| "Invalid task")?)) { println!("{}", row(&t)) },
        (Some("take"), _) => if let Some(t) = l.take(now) { println!("{}", row(&t)) },
        (Some("cancel"), Some(id)) => println!("{}", if l.cancel(id.parse().map_err(|_| "later cancel <number>")?) { "Cancelled." } else { "Nothing like that is waiting." }),
        _ => return Err("later show | list | take | cancel <number>".into()),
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

/// `openfall memory [show|forget|on|off]`
pub fn command(args: &[String]) -> Result<()> {
    let mut m = Memory::load();
    match args.first().map(String::as_str) {
        None | Some("show") => println!("{}", m.show()),
        Some("forget") => { m.clear(); crate::agent::diary::clear(); println!("Forgotten.") }
        Some("on") => { m.turn(true); println!("on") }
        Some("off") => { m.turn(false); crate::agent::diary::clear(); println!("off") }
        Some("state") => println!("{}", if m.off { "off" } else { "on" }),
        _ => return Err("memory show | forget | on | off".into()),
    }
    Ok(())
}
