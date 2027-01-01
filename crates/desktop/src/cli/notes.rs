use crate::{agent::app_notes::{list_at, notes}, engine::session::Result};

pub fn command(args: &[String]) -> Result<()> {
    let path = crate::providers::config_dir().ok_or("No config directory")?.join("notes.json");
    if args == ["list"] {
        println!("{}", serde_json::to_string(&list_at(&path)).map_err(|e| e.to_string())?);
        return Ok(());
    }
    let note = notes(&path, args)?;
    if args.len() == 1 { println!("{note}"); }
    Ok(())
}
