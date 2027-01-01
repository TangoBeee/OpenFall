use super::*;

fn release(os: &str, arch: &str) -> (&'static str,&'static str,&'static str) {
    match (os,arch) {
        ("windows","x86_64") => ("b5907/whisper-bin-x64.zip","ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b","Release"),
        ("windows","aarch64") => ("b5907/whisper-bin-win-cpu-arm64.zip","4e522946827dcbc517d3cd7ee8d6cfe760e8143076924ac8513622694aa3ccfd","Release"),
        ("linux","x86_64") => ("b5907/whisper-bin-ubuntu-x64.tar.gz","a6199027fe5b4239c84171d2bca4c0ff44ec86a515494d5a39b237b212d429bd","whisper-bin-ubuntu-x64"),
        ("linux","aarch64") => ("b5907/whisper-bin-ubuntu-arm64.tar.gz","da2e86ac058e1db0281167355428665b82c0d92e4506d186a3894bec55ceefef","whisper-bin-ubuntu-arm64"),
        _ => ("","",""),
    }
}

fn current() -> (&'static str,&'static str,&'static str) { release(env::consts::OS,env::consts::ARCH) }

pub(super) fn available() -> bool { !current().0.is_empty() }

fn cli(dir: &Path, sub: &str) -> Option<PathBuf> {
    let path = dir.join(sub).join(format!("whisper-cli{}",env::consts::EXE_SUFFIX));
    path.is_file().then_some(path)
}

fn checked(root: &Path, sub: &str) -> Result<PathBuf> {
    let path = cli(root,sub).ok_or("Cannot unpack the local speech program.")?;
    let mut cmd = Command::new(&path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd.arg("--help").output();
    // Windows says that a file it needs is not there.
    if out.as_ref().is_ok_and(|out| cfg!(windows) && out.status.code() == Some(0xC000_0135_u32 as i32)) {
        return Err("Windows lacks the Microsoft Visual C++ files that speech needs. Install “Visual C++ Redistributable” from Microsoft, then try again.".into());
    }
    if !out.is_ok_and(|out| out.status.success()) {
        return Err("This system is too old for the ready-made speech program. Openfall will use an installed whisper-cli instead. Install it and try again.".into());
    }
    Ok(path)
}

/// What the speech program needs from Microsoft came with Openfall. It looks for it beside itself.
fn runtime(ours: &Path, beside: &Path) {
    for file in fs::read_dir(ours).into_iter().flatten().flatten() {
        let to = beside.join(file.file_name());
        if !to.exists() { let _ = fs::copy(file.path(),to); }
    }
}

#[test]
fn the_speech_program_gets_what_it_needs_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let (ours,program) = (dir.path().join("speech"),dir.path().join("Release"));
    runtime(&ours,&program);
    for d in [&ours,&program] { fs::create_dir(d).unwrap(); }
    fs::write(ours.join("a.dll"),"ours").unwrap();
    fs::write(ours.join("b.dll"),"ours").unwrap();
    fs::write(program.join("b.dll"),"its own").unwrap();
    runtime(&ours,&program);
    assert_eq!(fs::read_to_string(program.join("a.dll")).unwrap(),"ours");
    assert_eq!(fs::read_to_string(program.join("b.dll")).unwrap(),"its own");
}

pub(super) fn installed(dir: &Path) -> Option<PathBuf> {
    if !available() { return None; }
    cli(&dir.join(format!("whisper-{}", current().1)),current().2)
}

pub(super) fn install(dir: &Path, agreed: bool) -> Result<()> {
    if !agreed || !available() { return Err("No approved speech download for this system.".into()); }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let work = tempfile::tempdir_in(dir).map_err(|e| e.to_string())?;
    let url = format!("https://github.com/ggml-org/whisper.cpp/releases/download/{}", current().0);
    let archive = install_verified(&work.path().join("release"),current().1,agreed,|part| fetch(part,&url))?;
    let unpack = work.path().join("program");
    fs::create_dir(&unpack).map_err(|e| e.to_string())?;
    let mut tar = system_tool("tar")?;
    let status = tar.arg("-xf").arg(archive).arg("-C").arg(&unpack).status().map_err(|e| e.to_string())?;
    if !status.success() { return Err("Cannot unpack the local speech program.".into()); }
    if cfg!(windows) {
        if let Some(ours) = env::current_exe().ok().and_then(|p| Some(p.parent()?.join("speech"))) { runtime(&ours,&unpack.join(current().2)); }
    }
    checked(&unpack,current().2)?;
    fs::rename(unpack,dir.join(format!("whisper-{}", current().1))).map_err(|e| e.to_string())
}

#[test]
fn portable_regression_release_layout() {
    let root = tempfile::tempdir().unwrap();
    assert!(install(root.path(),false).is_err());
    assert!(cli(root.path(),"Release").is_none());
    let bin = root.path().join("Release");
    fs::create_dir(&bin).unwrap();
    let file = bin.join(format!("whisper-cli{}",env::consts::EXE_SUFFIX));
    fs::write(&file,[]).unwrap();
    assert_eq!(cli(root.path(),"Release"),Some(file));
}

#[test]
fn portable_regression_ready_made() {
    assert_eq!(MODEL_SIZE_LABEL,"about 160 MB in all");
    for (os,arch,folder) in [("windows","x86_64","Release"),("windows","aarch64","Release"),
        ("linux","x86_64","whisper-bin-ubuntu-x64"),("linux","aarch64","whisper-bin-ubuntu-arm64")] {
        let (url,hash,sub) = release(os,arch);
        assert!(url.starts_with("b5907/") && hash.len()==64);
        assert_eq!(sub,folder);
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(sub);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(format!("whisper-cli{}",env::consts::EXE_SUFFIX)),[]).unwrap();
        assert!(checked(root.path(),sub).unwrap_err().contains("too old"));
    }
}
