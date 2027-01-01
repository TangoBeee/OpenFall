//! CLI management for optional external MCP tools (`openfall tools ...`).
//! Writes only to `tools.json`; never discovers, downloads, installs or enables tools on its own.
use crate::{
    engine::session::Result,
    mcp::client::config::{config_path, remove_server_in, secret_dir, split_command, write_private, ServerConfig, ToolsConfig, NO_SIGNIN_MSG},
};
use std::{collections::BTreeMap, io::Read, path::Path};

const HELP: &str = "Usage:
  openfall tools status
  openfall tools list
  openfall tools path
  openfall tools on | off
  openfall tools add NAME --command CMD [--arg A]... [--env VAR]... [--secret-file PATH] [--summary TEXT] [--read-only]
  openfall tools add NAME --url https://... [--bearer-env VAR] [--header-env H=VAR]... [--secret-file PATH] [--bearer-stdin] [--summary TEXT] [--read-only]
  openfall tools enable NAME | disable NAME | remove NAME";

pub fn command(args: &[String]) -> Result<()> {
    let path = config_path().ok_or("Config directory unavailable")?;
    command_in(&path, args, None)
}

fn write_bearer_secret(config_path: &Path, name: &str, key: &str) -> Result<String> {
    let trimmed = key.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c == '\r' || c == '\n' || c.is_control()) {
        return Err("Invalid key.".into());
    }
    let dir = secret_dir(config_path);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{name}.secret"));
    write_private(&file, format!("BEARER_TOKEN={trimmed}\n").as_bytes())?;
    Ok(file.to_string_lossy().into_owned())
}

fn command_in(path: &Path, args: &[String], stdin_override: Option<&str>) -> Result<()> {
    let mut cfg = ToolsConfig::load(path)?;
    match args.first().map(String::as_str) {
        None | Some("status") => {
            if !cfg.enabled {
                println!("off");
            } else {
                let n = cfg.servers.iter().filter(|s| s.enabled).count();
                println!("on ({n} enabled, {} total)", cfg.servers.len());
            }
            Ok(())
        }
        Some("path") => {
            println!("{}", path.display());
            Ok(())
        }
        Some("list") => {
            let rows: Vec<_> = cfg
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
            println!("{}", serde_json::json!({"enabled": cfg.enabled, "servers": rows}));
            Ok(())
        }
        Some("on") => {
            cfg.enabled = true;
            cfg.save(path)?;
            println!("External tools enabled.");
            Ok(())
        }
        Some("off") => {
            cfg.enabled = false;
            cfg.save(path)?;
            println!("External tools disabled.");
            Ok(())
        }
        Some("enable") => {
            let name = args.get(1).ok_or("Expected: openfall tools enable NAME")?;
            let srv = cfg.servers.iter_mut().find(|s| s.name == *name).ok_or_else(|| format!("No tool server named {name:?}."))?;
            srv.enabled = true;
            cfg.save(path)?;
            println!("Enabled {name}.");
            Ok(())
        }
        Some("disable") => {
            let name = args.get(1).ok_or("Expected: openfall tools disable NAME")?;
            let srv = cfg.servers.iter_mut().find(|s| s.name == *name).ok_or_else(|| format!("No tool server named {name:?}."))?;
            srv.enabled = false;
            cfg.save(path)?;
            println!("Disabled {name}.");
            Ok(())
        }
        Some("remove") => {
            let name = args.get(1).ok_or("Expected: openfall tools remove NAME")?;
            remove_server_in(path, name)?;
            println!("Removed {name}.");
            Ok(())
        }
        Some("add") => {
            let name = args.get(1).ok_or(HELP)?.clone();
            let mut srv = ServerConfig {
                name: name.clone(),
                enabled: false,
                read_only: false,
                summary: String::new(),
                command: None,
                args: vec![],
                env_vars: vec![],
                url: None,
                bearer_env: None,
                header_env: BTreeMap::new(),
                secret_file: None,
                oauth: None,
            };
            let mut bearer_stdin = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--command" => {
                        i += 1;
                        srv.command = Some(args.get(i).ok_or("Missing value for --command")?.clone());
                    }
                    "--arg" => {
                        i += 1;
                        srv.args.push(args.get(i).ok_or("Missing value for --arg")?.clone());
                    }
                    "--env" => {
                        i += 1;
                        srv.env_vars.push(args.get(i).ok_or("Missing value for --env")?.clone());
                    }
                    "--url" => {
                        i += 1;
                        srv.url = Some(args.get(i).ok_or("Missing value for --url")?.clone());
                    }
                    "--bearer-env" => {
                        i += 1;
                        srv.bearer_env = Some(args.get(i).ok_or("Missing value for --bearer-env")?.clone());
                    }
                    "--bearer-stdin" => {
                        bearer_stdin = true;
                    }
                    "--header-env" => {
                        i += 1;
                        let pair = args.get(i).ok_or("Missing value for --header-env")?;
                        let (h, v) = pair.split_once('=').ok_or("Use --header-env Header-Name=ENV_VAR")?;
                        srv.header_env.insert(h.trim().to_string(), v.trim().to_string());
                    }
                    "--secret-file" => {
                        i += 1;
                        srv.secret_file = Some(args.get(i).ok_or("Missing value for --secret-file")?.clone());
                    }
                    "--summary" => {
                        i += 1;
                        srv.summary = args.get(i).ok_or("Missing value for --summary")?.clone();
                    }
                    "--read-only" => {
                        srv.read_only = true;
                    }
                    "--enable" => {
                        srv.enabled = true;
                    }
                    "--oauth" | "--login" | "--signin" => {
                        return Err(NO_SIGNIN_MSG.into());
                    }
                    other => return Err(format!("Unknown option: {other}\n{HELP}")),
                }
                i += 1;
            }
            if srv.args.is_empty() {
                if let Some(cmd) = srv.command.take() {
                    if Path::new(&cmd).exists() {
                        srv.command = Some(cmd);
                    } else {
                        let (c, a) = split_command(&cmd)?;
                        srv.command = Some(c);
                        srv.args = a;
                    }
                }
            }
            srv.validate()?;
            if cfg.servers.iter().any(|s| s.name == name) {
                return Err(format!("Tool server {name:?} already exists. Remove it first to replace it."));
            }
            if bearer_stdin {
                let raw = match stdin_override {
                    Some(s) => s.to_owned(),
                    None => {
                        let mut buf = String::new();
                        std::io::stdin().lock().take(4096).read_to_string(&mut buf).map_err(|e| e.to_string())?;
                        buf
                    }
                };
                if !raw.trim().is_empty() {
                    srv.secret_file = Some(write_bearer_secret(path, &name, &raw)?);
                }
            }
            cfg.servers.push(srv);
            cfg.save(path)?;
            println!("Saved {name} to {} (off by default; enable it when ready).", path.display());
            Ok(())
        }
        _ => Err(HELP.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::client::config::{load_secret_file, split_command_with};

    #[test]
    fn split_command_handles_quotes_and_windows_backslashes() {
        assert_eq!(
            split_command_with("npx -y some-server", false).unwrap(),
            ("npx".into(), vec!["-y".into(), "some-server".into()])
        );
        assert_eq!(
            split_command_with(r#"npx -y "@scope/my server" 'single arg'"#, false).unwrap(),
            ("npx".into(), vec!["-y".into(), "@scope/my server".into(), "single arg".into()])
        );
        assert_eq!(
            split_command_with(r#""C:\Program Files\Tool\mcp.exe" --dir C:\Users\me\data"#, true).unwrap(),
            (r#"C:\Program Files\Tool\mcp.exe"#.into(), vec!["--dir".into(), r#"C:\Users\me\data"#.into()])
        );
        assert!(split_command_with("npx \"unclosed", false).is_err());
    }

    #[test]
    fn tools_add_splits_command_and_stores_0600_bearer_secret() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tools.json");
        let args: Vec<String> = ["add", "local", "--command", "npx -y some-server"]
            .into_iter().map(String::from).collect();
        command_in(&path, &args, None).unwrap();
        let cfg = ToolsConfig::load(&path).unwrap();
        assert_eq!(cfg.servers[0].command.as_deref(), Some("npx"));
        assert_eq!(cfg.servers[0].args, vec!["-y", "some-server"]);

        let remote: Vec<String> = ["add", "cal", "--url", "https://example.invalid/mcp", "--bearer-stdin"]
            .into_iter().map(String::from).collect();
        command_in(&path, &remote, Some("top-secret-token\n")).unwrap();
        let cfg = ToolsConfig::load(&path).unwrap();
        let sf = cfg.servers[1].secret_file.as_deref().unwrap();
        let loaded = load_secret_file(Path::new(sf)).unwrap();
        assert_eq!(loaded.get("BEARER_TOKEN").map(String::as_str), Some("top-secret-token"));
        assert!(!std::fs::read_to_string(&path).unwrap().contains("top-secret-token"));

        let rem: Vec<String> = ["remove", "cal"].into_iter().map(String::from).collect();
        command_in(&path, &rem, None).unwrap();
        assert!(!Path::new(sf).exists());
    }
}
