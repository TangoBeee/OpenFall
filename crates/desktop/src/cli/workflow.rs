use crate::{agent, engine::lines::Line, engine::session::{Result, Session}, agent::workflows::*};
use std::{fs, io::Write};

type Control = crate::mcp::Control;
fn learn(session: &mut Session, gate: &Control, args: &[String]) -> Result<Vec<Line>> {
    let mut input = String::new();
    std::io::stdin().read_line(&mut input).map_err(|e| e.to_string())?;
    let input = input.trim();
    if input.is_empty() {
        return Err(USAGE.into());
    }
    let provider = crate::flag(args, "--provider");
    let model = crate::flag(args, "--model").unwrap_or_default();
    let (steps, msg) = learn_request(session, gate, input, None, provider.as_deref(), &model)?;
    if !msg.is_empty() {
        println!("{msg}");
    }
    Ok(steps)
}

fn learn_request(
    session: &mut Session,
    gate: &Control,
    input: &str,
    warm_model: Option<Box<dyn crate::providers::Model + Send>>,
    provider: Option<&str>,
    model_name: &str,
) -> Result<(Vec<Line>, String)> {
    let input = input.trim();
    if input.is_empty() {
        return Err(USAGE.into());
    }
    if agent::guard::show_only(input) || agent::guard::wants_preview(input) {
        return Err("A screen mark has no actions to record.".into());
    }
    let mut record = Recording {
        enabled: true,
        ..Default::default()
    };
    let app = crate::cli::run::open_app(input, |name| session.has_app(name));
    if app.is_none() {
        if let Some(site) = crate::net::navigation::parse(input).filter(|s| !s.remainder) {
            let out = crate::cli::run::website(session, gate, &site)?;
            record.verified = out.ok;
            record.steps.push(Line::Act {
                verb: "website".into(),
                target: None,
                text: Some(format!("https://{}/", site.host)),
                expect: None,
                extra: vec![],
            });
            return Ok((record.template()?, out.message));
        }
    }
    let steps = match app {
        Some(line) => agent::commands(&[line]),
        None => agent::sure(session, gate, input),
    };
    let result = if let Ok(steps) = steps {
        agent::act(session, gate, &steps, &mut record)?
    } else {
        let mut model = match warm_model {
            Some(m) => m,
            None => {
                let p = provider.ok_or("Choose a provider for this request.")?;
                crate::providers::connect(p, model_name, agent::SYSTEM, gate)?
            }
        };
        agent::plan(session, gate, input, model.as_mut(), &mut record)?
    };
    Ok((record.template()?, result.message))
}

fn exists_in(dir: &std::path::Path, name: &str) -> bool {
    valid(name) && dir.join(format!("{name}.json")).symlink_metadata().is_ok_and(|m| m.is_file())
}

pub(crate) fn exists(name: &str) -> bool {
    valid(name)
        && crate::providers::config_dir()
            .map(|d| d.join("workflows"))
            .is_some_and(|dir| exists_in(&dir, name))
}

pub(crate) fn run_saved(session: &mut Session, gate: &Control, name: &str, args: &[String]) -> Result<agent::Outcome> {
    let dir = crate::providers::config_dir().ok_or("No data directory")?.join("workflows");
    run_saved_in(&dir, session, gate, name, args)
}

pub(crate) fn run_saved_in(dir: &std::path::Path, session: &mut Session, gate: &Control, name: &str, args: &[String]) -> Result<agent::Outcome> {
    if !valid(name) { return Err("Use 1–64 letters, digits, underscores or hyphens.".into()); }
    let path = dir.join(format!("{name}.json"));
    let mut steps = read_steps(&path)?;
    bind(&mut steps, args)?;
    match &steps[..] {
        [Line::Act { verb, text: Some(url), .. }] if verb == "website" => {
            let site = crate::net::navigation::parse(&format!("visit {url}"))
                .filter(|s| !s.remainder).ok_or("Invalid website")?;
            crate::cli::run::website(session, gate, &site)
        }
        _ => agent::actions(session, gate, &steps, &mut Recording::default()),
    }
}

/// Run a saved workflow from a bar/typed command (`run workflow NAME ...`).
/// Unknown names answer one plain sentence at once without calling a model.
pub(crate) fn run_from_text_in(dir: &std::path::Path, session: &mut Session, gate: &Control, name: &str, args: &[String]) -> Result<agent::Outcome> {
    if !exists_in(dir, name) {
        return Ok(agent::Outcome { message: format!("No saved workflow named “{name}”."), ok: true });
    }
    run_saved_in(dir, session, gate, name, args)
}

pub(crate) fn run_from_text(session: &mut Session, gate: &Control, name: &str, args: &[String]) -> Result<agent::Outcome> {
    let dir = crate::providers::config_dir().ok_or("No data directory")?.join("workflows");
    run_from_text_in(&dir, session, gate, name, args)
}

/// Record and save a workflow inside the bar's session and gate (`save workflow NAME: REQUEST`).
pub(crate) fn save_in_dir(
    dir: &std::path::Path,
    session: &mut Session,
    gate: &Control,
    name: &str,
    request: &str,
    warm_model: Option<Box<dyn crate::providers::Model + Send>>,
    provider: Option<&str>,
    model_name: &str,
) -> Result<agent::Outcome> {
    if !valid(name) {
        return Err("Use 1–64 letters, digits, underscores or hyphens.".into());
    }
    let path = dir.join(format!("{name}.json"));
    if path.try_exists().map_err(|e| e.to_string())? {
        return Ok(agent::Outcome {
            message: format!("Workflow “{name}” already exists. Forget it first."),
            ok: true,
        });
    }
    let (steps, _) = learn_request(session, gate, request, warm_model, provider, model_name)?;
    let data = serde_json::to_vec_pretty(&steps).map_err(|e| e.to_string())?;
    let io = |e: std::io::Error| e.to_string();
    fs::create_dir_all(dir).map_err(io)?;
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(io)?
        .write_all(&data)
        .map_err(io)?;
    Ok(agent::Outcome { message: format!("Saved workflow “{name}”."), ok: true })
}

pub(crate) fn save_from_text(
    session: &mut Session,
    gate: &Control,
    name: &str,
    request: &str,
    warm: crate::cli::run::Warm,
    provider: &str,
    model_name: &str,
) -> Result<agent::Outcome> {
    let dir = crate::providers::config_dir().ok_or("No data directory")?.join("workflows");
    if exists_in(&dir, name) {
        return Ok(agent::Outcome {
            message: format!("Workflow “{name}” already exists. Forget it first."),
            ok: true,
        });
    }
    let p = (provider != "local").then_some(provider);
    let model_box = warm.and_then(|h| h.join().ok()).and_then(|r| r.ok());
    save_in_dir(&dir, session, gate, name, request, model_box, p, model_name)
}

fn read_steps(path: &std::path::Path) -> Result<Vec<Line>> {
    let io = |e: std::io::Error| e.to_string();
    if !path.symlink_metadata().map_err(io)?.is_file() {
        return Err("Invalid workflow file".into());
    }
    let steps: Vec<Line> = serde_json::from_slice(&fs::read(path).map_err(io)?).map_err(|_| "Invalid workflow")?;
    if steps.is_empty() {
        return Err("Empty workflow".into());
    }
    Ok(steps)
}

pub(crate) fn list_at(dir: &std::path::Path) -> Vec<(String, Vec<String>)> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_file()) {
            if let Some(name) = entry.file_name().to_str().and_then(|s| s.strip_suffix(".json")).filter(|s| valid(s)) {
                let p = read_steps(&entry.path()).map(|s| params(&s)).unwrap_or_default();
                out.push((name.to_owned(), p));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub(crate) fn list_saved() -> Vec<(String, Vec<String>)> {
    crate::providers::config_dir().map(|d| list_at(&d.join("workflows"))).unwrap_or_default()
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub(crate) fn forget_saved(name: &str) -> Result<()> {
    if !valid(name) { return Err("Use 1–64 letters, digits, underscores or hyphens.".into()); }
    let path = crate::providers::config_dir().ok_or("No data directory")?.join("workflows").join(format!("{name}.json"));
    fs::remove_file(path).map_err(|e| e.to_string())
}

pub fn command(args: &[String], demo: bool) -> Result<()> {
    execute(args, demo).map_err(crate::providers::redact::scrub)
}
fn execute(args: &[String], demo: bool) -> Result<()> {
    let dir = crate::providers::config_dir().ok_or("No data directory")?.join("workflows");
    let io = |e: std::io::Error| e.to_string();
    if args == ["list", "--json"] {
        let rows: Vec<_> = list_at(&dir).into_iter().map(|(name, params)| serde_json::json!({"name": name, "params": params})).collect();
        println!("{}", serde_json::Value::from(rows));
        return Ok(());
    }
    if args == ["list"] {
        if !dir.try_exists().map_err(io)? {
            return Ok(());
        }
        let mut names = vec![];
        for entry in fs::read_dir(dir).map_err(io)? {
            let entry = entry.map_err(io)?;
            if entry.file_type().map_err(io)?.is_file() {
                if let Some(name) = entry
                    .file_name()
                    .to_str()
                    .and_then(|s| s.strip_suffix(".json"))
                    .filter(|s| valid(s))
                {
                    names.push(name.to_owned());
                }
            }
        }
        names.sort();
        for name in names {
            println!("{name}");
        }
        return Ok(());
    }
    let [op, name, rest @ ..] = args else { return Err(USAGE.into()) };
    if !valid(name) {
        return Err("Use 1–64 letters, digits, underscores or hyphens.".into());
    }
    let path = dir.join(format!("{name}.json"));
    let gate = Control::default();
    let session = || {
        let mut session = Session::new(crate::cli::desktop(demo), demo);
        session.yield_to_user = !demo;
        session.show = crate::ui::show::Show::start();
        session
    };
    match op.as_str() {
        "forget" if rest.is_empty() => fs::remove_file(path).map_err(io),
        "save" => {
            fs::create_dir_all(dir).map_err(io)?;
            if path.try_exists().map_err(io)? {
                return Err("Workflow exists. Forget it first.".into());
            }
            let data = serde_json::to_vec_pretty(&learn(&mut session(), &gate, rest)?).map_err(|e| e.to_string())?;
            let mut options = fs::OpenOptions::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            options
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(io)?
                .write_all(&data)
                .map_err(io)
        }
        "show" => {
            let steps = read_steps(&path)?;
            println!("{}", crate::providers::redact::scrub(serde_json::to_string_pretty(&steps).unwrap()));
            Ok(())
        }
        "run" => {
            let result = run_saved(&mut session(), &gate, name, rest)?;
            if !result.ok {
                return Err(result.message);
            }
            println!("{}", result.message);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

#[test]
fn workflow_list_extracts_parameters() {
    let dir = tempfile::tempdir().unwrap();
    let steps = vec![Line::Act {
        verb: "fill".into(),
        target: Some(crate::engine::lines::Target::Label("Search".into())),
        text: Some("$text1".into()),
        expect: None,
        extra: vec![],
    }];
    fs::write(dir.path().join("find.json"), serde_json::to_vec(&steps).unwrap()).unwrap();
    fs::write(dir.path().join("bad name.json"), b"[]").unwrap();
    assert_eq!(list_at(dir.path()), vec![("find".into(), vec!["text1".into()])]);
}

#[test]
fn run_from_text_handles_unknown_and_quoted_values() {
    let dir = tempfile::tempdir().unwrap();
    let gate = Control::default();
    let mut session = Session::new(crate::cli::desktop(true), true);
    let unknown = run_from_text_in(dir.path(), &mut session, &gate, "missing", &[]).unwrap();
    assert!(unknown.ok && unknown.message.contains("missing"));
    assert_eq!(session.steps, 0);

    let steps = vec![Line::Act {
        verb: "fill".into(),
        target: Some(crate::engine::lines::Target::Label("Note".into())),
        text: Some("$text1".into()),
        expect: None,
        extra: vec![],
    }];
    fs::write(dir.path().join("note.json"), serde_json::to_vec(&steps).unwrap()).unwrap();
    let cmd = format_run("note", &[("text1".into(), "a; b=c".into())]);
    let (name, args) = parse_run(&cmd).unwrap();
    let out = run_from_text_in(dir.path(), &mut session, &gate, &name, &args).unwrap();
    assert!(out.ok);
    assert!(session.steps >= 1);
}

#[test]
fn save_in_dir_refuses_existing_before_acting() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("taken.json"), b"[]").unwrap();
    let gate = Control::default();
    let mut session = Session::new(crate::cli::desktop(true), true);
    let out = save_in_dir(dir.path(), &mut session, &gate, "taken", "open Notes", None, None, "").unwrap();
    assert!(out.ok && out.message.contains("already exists"));
    assert_eq!(session.steps, 0);
}
