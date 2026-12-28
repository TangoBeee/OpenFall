// GitHub owner/repository, named by the build that is published. Empty in one of your own, which then never asks.
#[allow(dead_code)]
pub const REPOSITORY: &str = match option_env!("OPENFALL_REPOSITORY") {
    Some(name) => name,
    None => "",
};

fn stable(tag: &str) -> Option<[u64; 3]> {
    let tag = tag.strip_prefix('v').unwrap_or(tag);
    let (core, build) = tag.split_once('+').unwrap_or((tag, "0"));
    if build.split('.').any(|part| {
        part.is_empty() || !part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }) {
        return None;
    }
    let mut parts = core.split('.');
    let mut version = [0; 3];
    for n in &mut version {
        let part = parts.next()?;
        if part.starts_with('+') || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        *n = part.parse().ok()?;
    }
    parts.next().is_none().then_some(version)
}

fn release(repo: &str, current: &str, tag: &str) -> Option<String> {
    if repo.is_empty() {
        return None;
    }
    (stable(tag)? > stable(current)?)
        .then(|| format!("https://github.com/{repo}/releases/tag/{tag}"))
}

#[allow(dead_code)]
pub fn newer(tag: &str) -> bool { release("a/b", env!("CARGO_PKG_VERSION"), tag).is_some() }

fn recent(time: std::time::SystemTime, now: std::time::SystemTime) -> bool {
    now.duration_since(time)
        .map_or(true, |age| age.as_secs() < 86400)
}

#[cfg(any(not(test), not(target_os = "macos")))]
pub fn check(dir: &std::path::Path) -> Option<String> {
    use std::{fs, process::Command};
    if REPOSITORY.is_empty() || dir.join("updates-off").exists() {
        return None;
    }
    fs::create_dir_all(dir).ok()?;
    let cache = dir.join("release-tag");
    let lock = dir.join("release-check.lock");
    if fs::metadata(&lock)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() >= 86400))
    {
        fs::remove_file(&lock).ok()?;
    }
    fs::File::create_new(&lock).ok()?;
    let result = (|| {
        let recent = fs::metadata(&cache)
            .and_then(|m| m.modified())
            .is_ok_and(|t| recent(t, std::time::SystemTime::now()));
        // Record attempts before fetching so even failures are rate limited.
        if !recent {
            fs::write(&cache, "-").ok()?;
            let output = Command::new("curl")
                .args([
                    "-q",
                    "-fsS",
                    "--max-time",
                    "10",
                    "--max-filesize",
                    "1048576",
                ])
                .arg(format!(
                    "https://api.github.com/repos/{REPOSITORY}/releases/latest"
                ))
                .output()
                .ok()?;
            if !output.status.success() {
                return None;
            }
            #[cfg(not(target_os = "macos"))]
            let tag = serde_json::from_slice::<serde_json::Value>(&output.stdout).ok()?["tag_name"]
                .as_str()?
                .to_owned();
            #[cfg(target_os = "macos")]
            let tag = {
                use std::{io::Write, process::Stdio};
                let mut p = Command::new("/usr/bin/plutil")
                    .args(["-extract", "tag_name", "raw", "-o", "-", "-"])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok()?;
                p.stdin.take()?.write_all(&output.stdout).ok()?;
                let out = p.wait_with_output().ok()?;
                if !out.status.success() {
                    return None;
                }
                String::from_utf8(out.stdout).ok()?.trim().to_owned()
            };
            stable(&tag)?;
            fs::write(&cache, tag).ok()?;
        }
        release(
            REPOSITORY,
            env!("CARGO_PKG_VERSION"),
            &fs::read_to_string(cache).ok()?,
        )
    })();
    let _ = fs::remove_file(lock);
    result
}

#[test]
fn only_newer_stable_releases() {
    assert!(release("", "0.2.0", "v0.10.0").is_none());
    assert!(release("owner/repo", "0.2.0", "v0.10.0")
        .unwrap()
        .ends_with("/tag/v0.10.0"));
    for tag in [
        "0.1.9",
        "v0.2.0",
        "1.0.0-rc1",
        "1.0",
        "1.0.0/path",
        "01.0.0",
        "1.0.0+../",
        "1.0.0+",
    ] {
        assert!(release("owner/repo", "0.2.0", tag).is_none());
    }
}

#[test]
fn retry_after_a_full_day() {
    use std::time::{Duration, UNIX_EPOCH};
    let day = UNIX_EPOCH + Duration::from_secs(86400);
    assert!(recent(day, UNIX_EPOCH));
    assert!(recent(UNIX_EPOCH, day - Duration::from_secs(1)));
    assert!(!recent(UNIX_EPOCH, day));
}
