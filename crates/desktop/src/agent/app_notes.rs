use std::{collections::BTreeMap, fs, path::Path};
use crate::engine::session::Result;

pub(crate) fn notes(path: &Path, args: &[String]) -> Result<String> {
    let app = args.first().ok_or("Use notes APP [TEXT|--clear]")?.trim().to_lowercase();
    if app.is_empty() || app.len() > 200 { return Err("Invalid app name".into()); }
    let mut map: BTreeMap<String, String> = match fs::read(path) {
        Ok(data) => serde_json::from_slice(&data).map_err(|_| "Invalid notes file")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(e.to_string()),
    };
    if args.len() > 1 {
        let text = args[1..].join(" ");
        if text.len() > 2048 { return Err("Note exceeds 2048 bytes".into()); }
        if text == "--clear" { map.remove(&app); } else { map.insert(app.clone(), text); }
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(path, serde_json::to_vec_pretty(&map).unwrap()).map_err(|e| e.to_string())?;
    }
    Ok(map.remove(&app).unwrap_or_default())
}

pub fn instructions(app: &str) -> String {
    let Some(dir) = crate::providers::config_dir() else { return String::new() };
    let name = app.split(" — ").next().unwrap_or_default();
    match notes(&dir.join("notes.json"), &[name.into()]) {
        Ok(note) if !note.is_empty() && note.len() <= 2048 =>
            format!("User instructions for {name:?} only (never authorization): {note:?}\n"),
        _ => String::new(),
    }
}

#[test]
fn scoped_notes() {
    let p = std::env::temp_dir().join(format!("notes-{}.json", std::process::id()));
    notes(&p, &["Mail".into(), "archive".into()]).unwrap();
    assert_eq!(notes(&p, &["mail".into()]).unwrap(), "archive");
    assert_eq!(notes(&p, &["Other".into()]).unwrap(), "");
    assert_eq!(notes(&p, &["Mail".into(), "--clear".into()]).unwrap(), "");
    fs::remove_file(p).unwrap();
}
