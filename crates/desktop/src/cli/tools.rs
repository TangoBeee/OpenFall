//! CLI management for optional external MCP tools (`openfall tools ...`).
//! Writes only to `tools.json`; never discovers, downloads, installs or enables tools on its own.
use crate::{
    engine::session::Result,
    mcp::client::config::{config_path, ServerConfig, ToolsConfig, NO_SIGNIN_MSG},
};
use std::collections::BTreeMap;

const HELP: &str = "Usage:
  openfall tools status
  openfall tools list
  openfall tools path
  openfall tools on | off
  openfall tools add NAME --command CMD [--arg A]... [--env VAR]... [--secret-file PATH] [--summary TEXT] [--read-only]
  openfall tools add NAME --url https://... [--bearer-env VAR] [--header-env H=VAR]... [--secret-file PATH] [--summary TEXT] [--read-only]
  openfall tools enable NAME | disable NAME | remove NAME";

pub fn command(args: &[String]) -> Result<()> {
    let path = config_path().ok_or("Config directory unavailable")?;
    let mut cfg = ToolsConfig::load(&path)?;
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
            cfg.save(&path)?;
            println!("External tools enabled.");
            Ok(())
        }
        Some("off") => {
            cfg.enabled = false;
            cfg.save(&path)?;
            println!("External tools disabled.");
            Ok(())
        }
        Some("enable") => {
            let name = args.get(1).ok_or("Expected: openfall tools enable NAME")?;
            let srv = cfg.servers.iter_mut().find(|s| s.name == *name).ok_or_else(|| format!("No tool server named {name:?}."))?;
            srv.enabled = true;
            cfg.save(&path)?;
            println!("Enabled {name}.");
            Ok(())
        }
        Some("disable") => {
            let name = args.get(1).ok_or("Expected: openfall tools disable NAME")?;
            let srv = cfg.servers.iter_mut().find(|s| s.name == *name).ok_or_else(|| format!("No tool server named {name:?}."))?;
            srv.enabled = false;
            cfg.save(&path)?;
            println!("Disabled {name}.");
            Ok(())
        }
        Some("remove") => {
            let name = args.get(1).ok_or("Expected: openfall tools remove NAME")?;
            let before = cfg.servers.len();
            cfg.servers.retain(|s| s.name != *name);
            if cfg.servers.len() == before {
                return Err(format!("No tool server named {name:?}."));
            }
            cfg.save(&path)?;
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
            srv.validate()?;
            if cfg.servers.iter().any(|s| s.name == name) {
                return Err(format!("Tool server {name:?} already exists. Remove it first to replace it."));
            }
            cfg.servers.push(srv);
            cfg.save(&path)?;
            println!("Saved {name} to {} (off by default; enable it when ready).", path.display());
            Ok(())
        }
        _ => Err(HELP.into()),
    }
}
