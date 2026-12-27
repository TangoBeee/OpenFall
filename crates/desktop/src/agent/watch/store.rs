//! Local-only storage for learned routines: one 0600 JSON file per routine under config_dir/routines.
//! Never creates directories or files when off or when listing an empty store.
use super::Routine;
use crate::engine::session::Result;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn default_store() -> Result<Self> {
        let dir = crate::providers::config_dir()
            .ok_or("No data directory")?
            .join("routines");
        Ok(Self { dir })
    }

    pub fn in_dir(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// List all saved routine names (sorted). Never creates the directory if absent.
    pub fn list(&self) -> Result<Vec<String>> {
        if !self.dir.exists() {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
                continue;
            }
            if let Some(stem) = entry.file_name().to_str().and_then(|s| s.strip_suffix(".json")) {
                if valid_slug(stem) {
                    if let Ok(r) = self.load_slug(stem) {
                        names.push(r.name);
                    }
                }
            }
        }
        names.sort_by_key(|n| n.to_ascii_lowercase());
        Ok(names)
    }

    /// Load a routine by display name or slug.
    pub fn load(&self, name: &str) -> Result<Routine> {
        let slug = slugify(name).ok_or("Invalid routine name.")?;
        self.load_slug(&slug)
    }

    fn load_slug(&self, slug: &str) -> Result<Routine> {
        let path = self.path_for_slug(slug)?;
        let meta = path.symlink_metadata().map_err(|_| "Routine not found.".to_string())?;
        if !meta.is_file() {
            return Err("Invalid routine file.".into());
        }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|_| "Invalid routine file.".into())
    }

    /// Save a routine as a single 0600 file on this computer only.
    pub fn save(&self, routine: &Routine) -> Result<PathBuf> {
        if routine.steps.is_empty() {
            return Err("Nothing to save: routine has no steps.".into());
        }
        let slug = slugify(&routine.name).ok_or("Use a short name with letters or digits.")?;
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700));
        }
        let path = self.path_for_slug(&slug)?;
        if path.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) {
            return Err("Refusing to write through a symlink.".into());
        }
        let data = serde_json::to_vec_pretty(routine).map_err(|e| e.to_string())?;
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.open(&path)
            .map_err(|e| e.to_string())?
            .write_all(&data)
            .map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
        Ok(path)
    }

    /// Rename a saved routine.
    pub fn rename(&self, old_name: &str, new_name: &str) -> Result<Routine> {
        let old_slug = slugify(old_name).ok_or("Invalid routine name.")?;
        let new_slug = slugify(new_name).ok_or("Use a short name with letters or digits.")?;
        let mut routine = self.load_slug(&old_slug)?;
        let old_path = self.path_for_slug(&old_slug)?;
        let new_path = self.path_for_slug(&new_slug)?;
        if old_slug != new_slug && new_path.exists() {
            return Err(format!("A routine named “{}” already exists.", new_name.trim()));
        }
        routine.name = new_name.trim().to_string();
        self.save(&routine)?;
        if old_slug != new_slug {
            let _ = fs::remove_file(old_path);
        }
        Ok(routine)
    }

    /// Delete a saved routine.
    pub fn delete(&self, name: &str) -> Result<()> {
        let slug = slugify(name).ok_or("Invalid routine name.")?;
        let path = self.path_for_slug(&slug)?;
        fs::remove_file(path).map_err(|_| "Routine not found.".into())
    }

    fn path_for_slug(&self, slug: &str) -> Result<PathBuf> {
        if !valid_slug(slug) {
            return Err("Invalid routine name.".into());
        }
        Ok(self.dir.join(format!("{slug}.json")))
    }
}

pub fn valid_slug(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        && !s.starts_with('-')
}

/// Turn a human routine name ("Weekly Report") into a safe filename slug ("weekly-report").
pub fn slugify(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.contains("..") || trimmed.contains(['/', '\\']) {
        return None;
    }
    let mut out = String::new();
    for c in trimmed.to_ascii_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if (c.is_whitespace() || c == '-' || c == '_') && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 64 { break; }
    }
    let out = out.trim_matches('-').to_string();
    valid_slug(&out).then_some(out)
}
