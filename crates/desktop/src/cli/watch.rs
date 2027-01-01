//! `openfall watch list|show|run|rename|delete|finish`: CLI & bar interface for learned routines.
use crate::{
    agent::{
        self,
        watch::{
            RawEvent,
            record::{Recorder, name_with_model},
            replay,
            store::Store,
        },
    },
    engine::session::{Result, Session},
    keep_out,
    mcp::Control,
};
use std::{collections::BTreeMap, io::Read};

const USAGE: &str = "watch list | show NAME | run NAME [k=v ...] | rename OLD NEW | delete NAME | finish NAME [--save]";

pub fn command(args: &[String], demo: bool) -> Result<()> {
    execute(args, demo).map_err(crate::providers::redact::scrub)
}

fn execute(args: &[String], demo: bool) -> Result<()> {
    let store = Store::default_store()?;
    match args.first().map(String::as_str) {
        Some("list") => {
            let names = store.list()?;
            let rows: Vec<serde_json::Value> = names
                .into_iter()
                .filter_map(|n| {
                    let r = store.load(&n).ok()?;
                    Some(serde_json::json!({
                        "name": r.name,
                        "steps": r.steps.len(),
                        "params": r.params,
                    }))
                })
                .collect();
            println!("{}", serde_json::Value::from(rows));
            Ok(())
        }
        Some("show") => {
            let name = args.get(1).ok_or(USAGE)?;
            let r = store.load(name)?;
            println!("{}", r.plain_summary());
            Ok(())
        }
        Some("rename") => {
            let (old, new) = (args.get(1).ok_or(USAGE)?, args.get(2).ok_or(USAGE)?);
            let r = store.rename(old, new)?;
            println!("Renamed to “{}”.", r.name);
            Ok(())
        }
        Some("delete" | "forget") => {
            let name = args.get(1).ok_or(USAGE)?;
            store.delete(name)?;
            println!("Deleted routine “{name}”.");
            Ok(())
        }
        Some("finish") => {
            let name = args.get(1).ok_or(USAGE)?;
            let save = args.iter().any(|a| a == "--save");
            let mut buf = String::new();
            std::io::stdin().read_to_string(&mut buf).map_err(|e| e.to_string())?;
            let raw: Vec<RawEvent> = serde_json::from_str(buf.trim()).map_err(|_| "Invalid recorded events")?;
            let mut rec = Recorder::start(keep_out::rules());
            for ev in raw {
                if !rec.push(ev) { break; }
            }
            let mut routine = rec.finish(name);
            if let Some(provider) = crate::flag(args, "--provider") {
                let model_name = crate::flag(args, "--model").unwrap_or_default();
                let gate = Control::default();
                if let Ok(mut model) = crate::providers::connect(&provider, &model_name, agent::SYSTEM, &gate) {
                    name_with_model(&mut routine, model.as_mut(), &gate);
                }
            }
            if save {
                store.save(&routine)?;
            }
            println!("{}", routine.plain_summary());
            Ok(())
        }
        Some("run") => {
            let name = args.get(1).ok_or(USAGE)?;
            let routine = store.load(name)?;
            let mut values = BTreeMap::new();
            let mut i = 2;
            while i < args.len() {
                if matches!(args[i].as_str(), "--provider" | "--model") {
                    i += 2;
                    continue;
                }
                if args[i] == "--demo" {
                    i += 1;
                    continue;
                }
                if let Some((k, v)) = args[i].split_once('=') {
                    values.insert(k.to_string(), v.to_string());
                }
                i += 1;
            }
            let gate = Control::default();
            let mut session = Session::new(crate::cli::desktop(demo), demo);
            session.yield_to_user = !demo;
            session.show = crate::ui::show::Show::start();
            let mut model = if let Some(provider) = crate::flag(args, "--provider") {
                let model_name = crate::flag(args, "--model").unwrap_or_default();
                Some(crate::providers::connect(&provider, &model_name, agent::SYSTEM, &gate)?)
            } else {
                None
            };
            let m = model.as_mut().map(|m| m.as_mut() as &mut dyn crate::providers::Model);
            let report = replay::run(&mut session, &gate, &routine, &values, m)?;
            if !report.outcome.ok {
                return Err(report.outcome.message);
            }
            println!("{}", report.outcome.message);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
