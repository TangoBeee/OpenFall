//! Parameters are bound to fields, never interpreted as commands.
use crate::{
    engine::lines::{Line, Target},
    engine::session::{Result, Session},
};
use std::collections::BTreeMap;
pub(crate) const USAGE: &str =
    "workflow list | save NAME [--provider P] [--model M] (request on stdin) | show NAME | run NAME [k=v ...] | forget NAME";

#[derive(Default)]
pub struct Recording {
    pub(crate) enabled: bool,
    pub verified: bool,
    pub(crate) steps: Vec<Line>,
}
impl Recording {
    pub fn step(&mut self, line: &Line, session: &Session) {
        if matches!(line.verb(), "edit_range" | "select_range") {
            self.enabled = false;
            self.steps.clear();
        }
        if !self.enabled {
            return;
        }
        let mut line = line.clone();
        if let Line::Act { target: Some(t), .. } = &mut line {
            if let Target::Id(id) = *t {
                let name = session.label(id);
                if let Some(label) = name
                    .strip_prefix('“')
                    .and_then(|s| s.strip_suffix('”'))
                    .filter(|s| !s.ends_with('…'))
                {
                    *t = Target::Label(label.into());
                }
            }
        }
        self.steps.push(line);
    }
    pub(crate) fn template(mut self) -> Result<Vec<Line>> {
        if !self.verified || self.steps.is_empty() {
            return Err("No fully verified workflow to save.".into());
        }
        // A later wait or expectation can quote a value entered earlier.
        let mut entered = Vec::new();
        fields(&mut self.steps, |value, typed| {
            if typed && !value.trim().is_empty() {
                entered.push(value.trim().to_owned());
            }
            Ok(())
        })?;
        let mut values = BTreeMap::new();
        fields(&mut self.steps, |value, typed| {
            let lower = value.to_ascii_lowercase();
            let url = lower.contains("://")
                || lower.contains("www.")
                || crate::net::navigation::parse(&format!("visit {value}")).is_some_and(|s| !s.inferred);
            if typed
                || url
                || entered.iter().any(|v| value.contains(v))
                || value.starts_with('$')
                || crate::providers::redact::scrub(&*value) != *value
            {
                let kind = if url { "url" } else { "text" };
                let index = values.len() + 1;
                *value = values.entry(value.clone()).or_insert_with(|| format!("${kind}{index}")).clone();
            }
            Ok(())
        })?;
        Ok(self.steps)
    }
}

fn fields(lines: &mut [Line], mut visit: impl FnMut(&mut String, bool) -> Result<()>) -> Result<()> {
    for line in lines {
        let Line::Act {
            verb,
            target,
            text,
            expect,
            extra,
        } = line
        else {
            return Err(USAGE.into());
        };
        if matches!(target, Some(Target::Id(_))) || verb.ends_with("_at") {
            return Err("Workflow needs stable target labels.".into());
        }
        if let Some(value) = text {
            visit(value, matches!(verb.as_str(), "type" | "fill" | "website"))?;
        }
        if let Some(Target::Label(label)) = target {
            visit(label, false)?;
        }
        for value in expect.iter_mut().chain(extra) {
            visit(value, false)?;
        }
    }
    Ok(())
}
pub(crate) fn bind(lines: &mut [Line], args: &[String]) -> Result<()> {
    let mut params = BTreeMap::new();
    for pair in args.iter().filter(|s| *s != "--demo") {
        let (key, value) = pair.split_once('=').ok_or(USAGE)?;
        if params.insert(key, (value, false)).is_some() {
            return Err("Duplicate parameter".into());
        }
    }
    fields(lines, |value, typed| {
        if let Some(key) = value.strip_prefix('$') {
            let (v, used) = params.get_mut(key).ok_or_else(|| format!("Missing parameter {key}"))?;
            *used = true;
            *value = v.to_string();
        } else if typed {
            return Err("Expected a parameter".into());
        }
        Ok(())
    })?;
    if params.values().any(|(_, used)| !*used) {
        return Err("Unknown parameter".into());
    }
    Ok(())
}
pub(crate) fn valid(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent;
    use crate::engine::session::Gate;

    struct Retry;
    impl crate::providers::Model for Retry {
        fn label(&self) -> String {
            "test".into()
        }
        fn turn(&mut self, _: &str, _: &dyn Gate, send: &mut dyn FnMut(&str) -> bool) -> Result<String> {
            for chunk in ["fill 1 \"first\"\ncli", "", "fill 1 \"first\"\nclick 3\ndone \"Deleted\"\n"] {
                if !send(chunk) {
                    break;
                }
            }
            Ok(String::new())
        }
    }
    struct Review(bool);
    impl Gate for Review {
        fn check(&self) -> Result<()> {
            Ok(())
        }
        fn ask(&self, _: &str, _: &str) -> Result<()> {
            if self.0 {
                Ok(())
            } else {
                Err("declined".into())
            }
        }
    }
    #[test]
    fn restart_then_replay_requires_new_approval() {
        let mut session = Session::new(crate::cli::desktop(true), true);
        let mut record = Recording {
            enabled: true,
            ..Default::default()
        };
        assert!(
            agent::plan(&mut session, &Review(true), "test", &mut Retry, &mut record)
                .unwrap()
                .ok
        );
        assert_eq!(session.steps, 2);
        let data = serde_json::to_string(&record.template().unwrap()).unwrap();
        assert!(data.contains("Delete note") && !data.contains("first"));
        let mut steps: Vec<Line> = serde_json::from_str(&data).unwrap();
        bind(&mut steps, &["text1=second".into()]).unwrap();
        let mut fresh = Session::new(crate::cli::desktop(true), true);
        let result = agent::actions(&mut fresh, &Review(false), &steps, &mut Recording::default());
        assert!(matches!(result,Err(e) if e.starts_with("Denied")));
    }

    #[test]
    fn parameters_are_data() {
        let steps = agent::commands(&[r#"fill "Note" "private""#.into(), r#"type "https://example.org""#.into()]).unwrap();
        let mut steps = Recording {
            verified: true,
            steps,
            ..Default::default()
        }
        .template()
        .unwrap();
        let saved = serde_json::to_string(&steps).unwrap();
        assert!(!saved.contains("private") && !saved.contains("example.org"));
        assert!(bind(&mut steps, &[]).is_err());
        bind(&mut steps, &["text1=a\nkey enter".into(), "url2=https://example.test?q=a".into()]).unwrap();
        assert!(matches!(&steps[0],Line::Act{text:Some(s),..} if s=="a\nkey enter"));
        assert!(!valid("../key"));
    }
}
