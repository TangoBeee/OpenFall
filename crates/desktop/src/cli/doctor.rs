use crate::{providers::models, platform};
use std::process::Command;

pub(crate) fn doctor() {
    let mut ok = true;
    match platform::doctor() {
        Ok(s) => println!("✓ {s}"),
        Err(e) => {
            ok = false;
            println!("✗ {e}")
        }
    }
    let agents = models::catalog();
    for a in agents.as_array().into_iter().flatten() {
        let mark = if a["available"] == true { "✓" } else { "·" };
        println!("{mark} {} {}", a["name"].as_str().unwrap_or_default(), a["hint"].as_str().unwrap_or_default());
    }
    let curl = Command::new("curl").arg("--version").output().is_ok_and(|o| o.status.success());
    println!("{} curl (for API keys)", if curl { "✓" } else { "✗" });
    if !ok {
        std::process::exit(1)
    }
}
