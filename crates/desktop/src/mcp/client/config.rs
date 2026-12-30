//! Settings and secret loading for external MCP tool servers.
//! Off by default: nothing is discovered, installed, downloaded or enabled on its own.
//! Secrets are referenced only as environment variable names or a 0600 file, never raw in config or args.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// One configured MCP server in `tools.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServerConfig {
    pub name: String,
    #[serde(default)]
    pub enabled: bool,
    /// Person's explicit mark that this server is read-only. Still requires the tool's own readOnlyHint.
    #[serde(default)]
    pub read_only: bool,
    /// Optional short description or keywords to match requests without starting the server.
    #[serde(default)]
    pub summary: String,
    /// Local stdio program.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Names of host environment variables forwarded to a stdio server (never raw secret values).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_vars: Vec<String>,
    /// Remote HTTPS MCP endpoint (`https://` only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Name of a host env var whose value is sent as `Authorization: Bearer <val>` over HTTPS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bearer_env: Option<String>,
    /// Map of HTTP header name -> host env var name (never raw secret values).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub header_env: BTreeMap<String, String>,
    /// Path to a 0600 file containing `KEY=VALUE` lines (env for stdio, or headers for HTTPS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_file: Option<String>,
    /// Rejected if present: sign-in / OAuth flows are not supported yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth: Option<serde_json::Value>,
}

/// Top-level `tools.json` file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolsConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub servers: Vec<ServerConfig>,
}

/// Cached metadata and approved description digests in `tools_seen.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SeenStore {
    /// server_name -> list of (tool_name, one_line_summary) cached from last tools/list.
    #[serde(default)]
    pub cached: BTreeMap<String, Vec<CachedTool>>,
    /// "server/tool" -> digest of (name, description, inputSchema, annotations) when last approved.
    #[serde(default)]
    pub approved: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CachedTool {
    pub name: String,
    pub summary: String,
}

pub const NO_SIGNIN_MSG: &str =
    "Sign-in and OAuth flows for external tools are not supported yet. Use an environment variable name or a 0600 secret file instead.";

pub fn config_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("OPENFALL_TOOLS_FILE") {
        let p = p.trim();
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    Some(crate::providers::config_dir()?.join("tools.json"))
}

pub fn seen_path(config: &Path) -> PathBuf {
    config.with_file_name("tools_seen.json")
}

pub fn secret_dir(config_path: &Path) -> PathBuf {
    config_path.parent().unwrap_or_else(|| Path::new(".")).join("tool-secrets")
}

/// Remove a configured tool server by name, saving `tools.json` and deleting any managed
/// secret file inside `tool-secrets/` that belonged to it.
pub fn remove_server_in(path: &Path, name: &str) -> Result<ToolsConfig, String> {
    let mut cfg = ToolsConfig::load(path)?;
    let old_secret = cfg
        .servers
        .iter()
        .find(|s| s.name == name)
        .and_then(|s| s.secret_file.clone());
    let before = cfg.servers.len();
    cfg.servers.retain(|s| s.name != name);
    if cfg.servers.len() == before {
        return Err(format!("No tool server named {name:?}."));
    }
    cfg.save(path)?;
    if let Some(sf) = old_secret {
        let p = PathBuf::from(sf);
        if p.parent() == Some(secret_dir(path).as_path()) {
            let _ = fs::remove_file(p);
        }
    }
    Ok(cfg)
}

pub fn valid_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 48 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err("Tool server name must be 1-48 ASCII letters, digits, '-' or '_'.".into());
    }
    Ok(())
}

pub fn valid_env_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 128
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || name.as_bytes()[0].is_ascii_digit()
    {
        return Err(format!("Invalid environment variable name: {name:?}. Pass the variable name, not a secret value."));
    }
    Ok(())
}

/// Validate a remote MCP URL: must be `https://`, no embedded credentials, no control chars.
pub fn validate_https_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > 500 || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Tool URL must be a single https:// address with no spaces or control characters.".into());
    }
    let rest = trimmed
        .strip_prefix("https://")
        .ok_or_else(|| "Remote tool servers must use https://.".to_string())?;
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host_port.is_empty() || host_port.contains('@') {
        return Err("Tool URL must have a valid host and must not contain embedded credentials.".into());
    }
    Ok(trimmed.to_string())
}

/// Split a command line like a shell: double and single quotes, and on Windows backslashes stay literal.
/// Returns `(command, args)`.
pub fn split_command(input: &str) -> Result<(String, Vec<String>), String> {
    split_command_with(input, cfg!(windows))
}

pub fn split_command_with(input: &str, windows: bool) -> Result<(String, Vec<String>), String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some('\'') => {
                if c == '\'' {
                    quote = None;
                } else {
                    cur.push(c);
                }
            }
            Some('"') => {
                if c == '"' {
                    quote = None;
                } else if c == '\\' {
                    if windows {
                        if chars.peek() == Some(&'"') {
                            cur.push(chars.next().unwrap());
                        } else {
                            cur.push('\\');
                        }
                    } else if let Some(&next) = chars.peek() {
                        if next == '"' || next == '\\' {
                            cur.push(chars.next().unwrap());
                        } else {
                            cur.push('\\');
                        }
                    } else {
                        cur.push('\\');
                    }
                } else {
                    cur.push(c);
                }
            }
            None => {
                if c.is_whitespace() {
                    if in_word {
                        words.push(std::mem::take(&mut cur));
                        in_word = false;
                    }
                } else if c == '\'' || c == '"' {
                    quote = Some(c);
                    in_word = true;
                } else if c == '\\' && !windows {
                    in_word = true;
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    } else {
                        cur.push('\\');
                    }
                } else {
                    cur.push(c);
                    in_word = true;
                }
            }
            Some(_) => unreachable!(),
        }
    }
    if quote.is_some() {
        return Err("Unclosed quote in command.".into());
    }
    if in_word {
        words.push(cur);
    }
    let mut it = words.into_iter();
    let cmd = it.next().filter(|s| !s.is_empty()).ok_or_else(|| "Command is required.".to_string())?;
    Ok((cmd, it.collect()))
}

/// Reject args that look like raw inline secrets (tokens, Bearer headers, API keys).
fn arg_looks_secret(arg: &str) -> bool {
    let low = arg.to_ascii_lowercase();
    if low.contains("bearer ") || low.contains("sk-") || low.contains("ghp_") || low.contains("xoxb-") {
        return true;
    }
    let (key, _) = low.split_once('=').unwrap_or((&low, ""));
    let key = key.trim_start_matches('-');
    ["token", "secret", "password", "apikey", "api_key", "api-key", "auth"].iter().any(|w| {
        if low.contains('=') { key.contains(w) }
        else { low.starts_with('-') && key.strip_suffix(w).is_some_and(|s| s.is_empty() || s.ends_with(['-', '_'])) }
    })
}

impl ServerConfig {
    pub fn validate(&self) -> Result<(), String> {
        valid_name(&self.name)?;
        if self.oauth.is_some() {
            return Err(NO_SIGNIN_MSG.into());
        }
        let has_cmd = self.command.as_ref().is_some_and(|c| !c.trim().is_empty());
        let has_url = self.url.as_ref().is_some_and(|u| !u.trim().is_empty());
        match (has_cmd, has_url) {
            (true, true) => return Err(format!("Server {:?} cannot set both command and url.", self.name)),
            (false, false) => return Err(format!("Server {:?} must set either command or url.", self.name)),
            (true, false) => {
                let cmd = self.command.as_deref().unwrap_or("").trim();
                if cmd.chars().any(|c| c.is_control()) {
                    return Err("Command must not contain control characters.".into());
                }
                for a in &self.args {
                    if a.chars().any(|c| c.is_control()) {
                        return Err("Command arguments must not contain control characters.".into());
                    }
                    if arg_looks_secret(a) {
                        return Err("Do not put secrets in command arguments; use env_vars or a 0600 secret_file.".into());
                    }
                }
            }
            (false, true) => {
                validate_https_url(self.url.as_deref().unwrap_or(""))?;
            }
        }
        for v in &self.env_vars {
            valid_env_name(v)?;
        }
        if let Some(ref b) = self.bearer_env {
            valid_env_name(b)?;
        }
        for (hdr, env_name) in &self.header_env {
            if hdr.is_empty() || hdr.chars().any(|c| c.is_control() || c == ':' || c == '\r' || c == '\n') {
                return Err(format!("Invalid HTTP header name: {hdr:?}."));
            }
            valid_env_name(env_name)?;
        }
        Ok(())
    }

    pub fn is_https(&self) -> bool {
        self.url.as_ref().is_some_and(|u| !u.trim().is_empty())
    }
}

impl ToolsConfig {
    /// Load from `path`. Missing file means disabled with no servers (zero cost, off by default).
    pub fn load(path: &Path) -> Result<Self, String> {
        let data = match fs::read_to_string(path) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("Could not read tools config: {e}")),
        };
        let cfg: Self = serde_json::from_str(&data).map_err(|e| format!("Invalid tools.json: {e}"))?;
        let mut names = BTreeSet::new();
        for s in &cfg.servers {
            s.validate()?;
            if !names.insert(s.name.clone()) {
                return Err(format!("Duplicate tool server name: {:?}", s.name));
            }
        }
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for s in &self.servers {
            s.validate()?;
            if !names.insert(s.name.clone()) {
                return Err(format!("Duplicate tool server name: {:?}", s.name));
            }
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_private(path, body.as_bytes())
    }

    pub fn enabled_servers(&self) -> Vec<&ServerConfig> {
        if !self.enabled {
            return vec![];
        }
        self.servers.iter().filter(|s| s.enabled).collect()
    }
}

impl SeenStore {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_private(path, body.as_bytes())
    }
}

pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut opts = fs::OpenOptions::new();
    opts.create(true).write(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let mut f = opts.open(path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
    }
    f.write_all(bytes).map_err(|e| e.to_string())
}

/// Read `KEY=VALUE` pairs from a 0600 file. Refuses symlinks and group/world-readable files on Unix.
/// Registers every secret value with `providers::redact` so it never leaks into logs or prompts.
pub fn load_secret_file(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("Secret file unreadable: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Secret file must be a regular file, not a symlink.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(format!("Secret file permissions are {:04o}; must be 0600 (owner read/write only).", mode));
        }
    }
    if meta.len() > 64 * 1024 {
        return Err("Secret file is too large (max 64 KiB).".into());
    }
    let content = fs::read_to_string(path).map_err(|e| format!("Could not read secret file: {e}"))?;
    let mut out = BTreeMap::new();
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| "Each line in secret_file must be KEY=VALUE.".to_string())?;
        let key = k.trim();
        let val = v.trim();
        if key.is_empty() || key.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err("Invalid key name in secret_file.".into());
        }
        if !val.is_empty() {
            crate::providers::redact::register(val);
        }
        out.insert(key.to_string(), val.to_string());
    }
    Ok(out)
}

/// Resolve environment variables for a stdio server, registering values for redaction.
pub fn resolve_stdio_env(cfg: &ServerConfig) -> Result<Vec<(String, String)>, String> {
    let mut env = BTreeMap::new();
    for var in &cfg.env_vars {
        valid_env_name(var)?;
        if let Ok(val) = std::env::var(var) {
            if !val.is_empty() {
                crate::providers::redact::register(&val);
                env.insert(var.clone(), val);
            }
        }
    }
    if let Some(ref file) = cfg.secret_file {
        for (k, v) in load_secret_file(Path::new(file))? {
            env.insert(k, v);
        }
    }
    Ok(env.into_iter().collect())
}

/// Resolve HTTP headers for an HTTPS server, registering values for redaction.
pub fn resolve_https_headers(cfg: &ServerConfig) -> Result<Vec<(String, String)>, String> {
    let mut headers = BTreeMap::new();
    if let Some(ref b) = cfg.bearer_env {
        valid_env_name(b)?;
        let val = std::env::var(b)
            .ok()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("Environment variable {b} is not set for tool server {:?}.", cfg.name))?;
        crate::providers::redact::register(&val);
        headers.insert("Authorization".to_string(), format!("Bearer {val}"));
    }
    for (hdr, var) in &cfg.header_env {
        valid_env_name(var)?;
        let val = std::env::var(var)
            .ok()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("Environment variable {var} is not set for tool server {:?}.", cfg.name))?;
        crate::providers::redact::register(&val);
        headers.insert(hdr.clone(), val);
    }
    if let Some(ref file) = cfg.secret_file {
        for (k, v) in load_secret_file(Path::new(file))? {
            if k.eq_ignore_ascii_case("BEARER_TOKEN") || k.eq_ignore_ascii_case("AUTHORIZATION") {
                let auth = if v.to_ascii_lowercase().starts_with("bearer ") { v } else { format!("Bearer {v}") };
                headers.insert("Authorization".to_string(), auth);
            } else {
                headers.insert(k, v);
            }
        }
    }
    Ok(headers.into_iter().collect())
}

#[cfg(test)]
mod remove_tests {
    use super::*;

    #[test]
    fn remove_server_in_deletes_managed_secret_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tools.json");
        let managed_dir = secret_dir(&path);
        fs::create_dir_all(&managed_dir).unwrap();
        let managed_secret = managed_dir.join("cal.secret");
        write_private(&managed_secret, b"BEARER_TOKEN=abc\n").unwrap();
        let external_secret = dir.path().join("other.secret");
        write_private(&external_secret, b"BEARER_TOKEN=xyz\n").unwrap();

        let mk = |name: &str, sf: &Path| ServerConfig {
            name: name.into(),
            enabled: false,
            read_only: false,
            summary: String::new(),
            command: None,
            args: vec![],
            env_vars: vec![],
            url: Some("https://example.invalid/mcp".into()),
            bearer_env: None,
            header_env: BTreeMap::new(),
            secret_file: Some(sf.to_string_lossy().into_owned()),
            oauth: None,
        };
        let cfg = ToolsConfig {
            enabled: true,
            servers: vec![mk("cal", &managed_secret), mk("ext", &external_secret)],
        };
        cfg.save(&path).unwrap();

        let after = remove_server_in(&path, "cal").unwrap();
        assert_eq!(after.servers.len(), 1);
        assert!(!managed_secret.exists());

        let after = remove_server_in(&path, "ext").unwrap();
        assert!(after.servers.is_empty());
        assert!(external_secret.exists());
        assert!(remove_server_in(&path, "missing").is_err());
    }
}
