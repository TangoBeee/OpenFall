use crate::{agent::app_notes::notes, engine::session::Result};

pub fn command(args: &[String]) -> Result<()> {
    let path = crate::providers::config_dir().ok_or("No config directory")?.join("notes.json");
    let note = notes(&path, args)?;
    if args.len() == 1 { println!("{note}"); }
    Ok(())
}
