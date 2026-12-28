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
    if agent::guard::show_only(input) || agent::guard::wants_preview(input) { return Err("A screen mark has no actions to record.".into()); }
    let mut record = Recording {
        enabled: true,
        ..Default::default()
    };
    let app = crate::cli::run::open_app(input, |name| session.has_app(name));
    if app.is_none() {
        if let Some(site) = crate::net::navigation::parse(input).filter(|s| !s.remainder) {
            record.verified = crate::cli::run::website(session, gate, &site)?.ok;
            record.steps.push(Line::Act {
                verb: "website".into(),
                target: None,
                text: Some(format!("https://{}/", site.host)),
                expect: None,
                extra: vec![],
            });
            return record.template();
        }
    }
    let steps = match app {
        Some(line) => agent::commands(&[line]),
        None => agent::sure(session, gate, input),
    };
    let result = if let Ok(steps) = steps {
        agent::act(session, gate, &steps, &mut record)?
    } else {
        let provider = crate::flag(args, "--provider").ok_or("Choose a provider for this request.")?;
        let model = crate::flag(args, "--model").unwrap_or_default();
        let mut model = crate::providers::connect(&provider, &model, agent::SYSTEM, gate)?;
        agent::plan(session, gate, input, model.as_mut(), &mut record)?
    };
    println!("{}", result.message);
    record.template()
}

pub(crate) fn exists(name: &str) -> bool {
    valid(name)
        && crate::providers::config_dir()
            .map(|d| d.join("workflows").join(format!("{name}.json")))
            .is_some_and(|p| p.symlink_metadata().is_ok_and(|m| m.is_file()))
}

pub(crate) fn run_saved(session: &mut Session, gate: &Control, name: &str, args: &[String]) -> Result<agent::Outcome> {
    if !valid(name) { return Err("Use 1–64 letters, digits, underscores or hyphens.".into()); }
    let path = crate::providers::config_dir().ok_or("No data directory")?
        .join("workflows").join(format!("{name}.json"));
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

pub fn command(args: &[String], demo: bool) -> Result<()> {
    execute(args, demo).map_err(crate::providers::redact::scrub)
}
fn execute(args: &[String], demo: bool) -> Result<()> {
    let dir = crate::providers::config_dir().ok_or("No data directory")?.join("workflows");
    let io = |e: std::io::Error| e.to_string();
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
