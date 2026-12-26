use crate::{providers::models::{file, ids, Server}, engine::session::Result};
use std::{fs, io::Write};

pub(crate) fn list() {
    println!("{}", serde_json::json!(crate::providers::models::list()));
}

pub fn command(args: &[String]) -> Result<()> {
    let [action,name,flags @ ..] = args else { return Err("Expected models add NAME or models test NAME".into()) };
    if action == "test" && flags.is_empty() {
        let server = Server::load(name)?;
        let headers = server.headers()?;
        let data = crate::providers::get_models(&format!("{}/models", server.base), &headers)?;
        println!("Reachable. Models: {}", ids(&data)?.join(", "));
        return Ok(());
    }
    let mut server = Server {base:String::new(), model:String::new(), key:None};
    if action != "add" || flags.len() % 2 != 0 {
        return Err("Expected models add NAME --base-url URL --model M [--key-from-store NAME]".into());
    }
    for pair in flags.chunks_exact(2) {
        if pair[1].is_empty() { return Err("Empty server option".into()); }
        match pair[0].as_str() {
            "--model" if server.model.is_empty() => server.model = pair[1].clone(),
            "--base-url" if server.base.is_empty() => server.base = pair[1].clone(),
            "--key-from-store" if server.key.is_none() => server.key = Some(pair[1].clone()),
            _ => return Err("Invalid or duplicate server option".into()),
        }
    }
    let path = file(name)?;
    let data = serde_json::to_vec(&server.validate()?).map_err(|e| e.to_string())?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::File::create_new(path).and_then(|mut f| f.write_all(&data)).map_err(|e| e.to_string())?;
    println!("Saved. Run openfall models test {name} before using --provider {name}.");
    Ok(())
}
