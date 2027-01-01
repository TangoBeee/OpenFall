//! `openfall extension [status|on|off|pair|bridge]`
use crate::{browser::bridge, engine::session::Result};

pub fn command(args: &[String]) -> Result<()> {
    let dir = bridge::state_dir()?;
    let targets = bridge::default_targets();
    match args.first().map(String::as_str) {
        Some("status") | None => {
            match bridge::status(&dir) {
                bridge::Status::Off => println!("off"),
                bridge::Status::WaitingPair => println!("on (waiting for pairing)"),
                bridge::Status::Paired { connected: true } => println!("on (connected)"),
                bridge::Status::Paired { connected: false } => println!("on (paired)"),
            }
            Ok(())
        }
        Some("on") => {
            let mut ids = Vec::new();
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--id" {
                    let id = args.get(i + 1).ok_or("Expected Chromium extension id after --id")?;
                    ids.push(id.clone());
                    i += 2;
                } else {
                    return Err(format!("Unknown argument: {}", args[i]));
                }
            }
            let exe = std::env::current_exe().map_err(|_| "Cannot locate openfall binary")?;
            let code = bridge::enable(&dir, &targets, &exe, &ids)?;
            println!("{code}");
            Ok(())
        }
        Some("off") => {
            bridge::disable(&dir, &targets)?;
            println!("off");
            Ok(())
        }
        Some("pair") => {
            let code = bridge::new_pair_code(&dir)?;
            println!("{code}");
            Ok(())
        }
        Some("bridge") => bridge::serve_stdio(),
        Some(other) => Err(format!(
            "Unknown extension subcommand {other:?}. Use: status | on [--id ID] | off | pair | bridge"
        )),
    }
}
