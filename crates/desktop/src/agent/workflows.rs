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
pub(crate) fn params(lines: &[Line]) -> Vec<String> {
    let mut out = Vec::new();
    let mut copy = lines.to_vec();
    let _ = fields(&mut copy, |value, _| {
        if let Some(key) = value.strip_prefix('$') {
            if !key.is_empty() && !out.iter().any(|k| k == key) {
                out.push(key.to_owned());
            }
        }
        Ok(())
    });
    out
}

pub(crate) fn valid(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

/// True when the whole request is a bare `run workflow …` or `save workflow …` command.
pub(crate) fn is_command(text: &str) -> bool {
    parse_run(text).is_some() || parse_save(text).is_some()
}

/// Format a menu run into the plain words the engine parses without a model.
#[cfg_attr(any(target_os = "macos", target_os = "android"), allow(dead_code))]
pub(crate) fn format_run(name: &str, pairs: &[(String, String)]) -> String {
    if pairs.is_empty() {
        return format!("run workflow {name}");
    }
    let parts: Vec<String> = pairs
        .iter()
        .map(|(k, v)| {
            if v.is_empty() || v.contains([';', '=', '"', '\\', '\n', '\r']) || v.trim() != v {
                format!("{k}={}", serde_json::to_string(v).unwrap())
            } else {
                format!("{k}={v}")
            }
        })
        .collect();
    format!("run workflow {name} with {}", parts.join("; "))
}

/// Format a menu save into the plain words the engine parses without a model.
#[cfg_attr(any(target_os = "macos", target_os = "android"), allow(dead_code))]
pub(crate) fn format_save(name: &str, request: &str) -> String {
    format!("save workflow {name}: {request}")
}

/// Parse `"run workflow NAME"` or `"run workflow NAME with k=v; k2=v2"`.
/// Values containing `;` or `=` may be JSON-quoted strings.
pub(crate) fn parse_run(text: &str) -> Option<(String, Vec<String>)> {
    let s = text.trim();
    let head = s.get(..13)?;
    if !head.eq_ignore_ascii_case("run workflow ") {
        return None;
    }
    let rest = s[13..].trim();
    if rest.is_empty() {
        return None;
    }
    let (raw_name, after) = match rest.find(char::is_whitespace) {
        Some(i) => (&rest[..i], rest[i..].trim()),
        None => (rest, ""),
    };
    if after.is_empty() {
        let name = raw_name.trim_end_matches(['.', '!', '?']);
        return valid(name).then(|| (name.to_owned(), Vec::new()));
    }
    if !valid(raw_name) {
        return None;
    }
    let with_head = after.get(..5)?;
    if !with_head.eq_ignore_ascii_case("with ") {
        return None;
    }
    let args = split_kv_params(after[5..].trim())?;
    Some((raw_name.to_owned(), args))
}

fn split_kv_params(s: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_quote = false;
    let mut esc = false;
    for (i, ch) in s.char_indices() {
        if in_quote {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_quote = false;
            }
        } else if ch == '"' {
            in_quote = true;
        } else if ch == ';' {
            parts.push(&s[start..i]);
            start = i + 1;
        }
    }
    if in_quote {
        return None;
    }
    parts.push(&s[start..]);
    let mut out = Vec::new();
    for seg in parts {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        let (k, raw_v) = seg.split_once('=')?;
        let k = k.trim();
        if k.is_empty() {
            return None;
        }
        let raw_v = raw_v.trim();
        let v = if raw_v.starts_with('"') {
            serde_json::from_str::<String>(raw_v).ok()?
        } else {
            raw_v.to_owned()
        };
        out.push(format!("{k}={v}"));
    }
    Some(out)
}

/// Parse `"save workflow NAME: REQUEST"`.
pub(crate) fn parse_save(text: &str) -> Option<(String, String)> {
    let s = text.trim();
    let head = s.get(..14)?;
    if !head.eq_ignore_ascii_case("save workflow ") {
        return None;
    }
    let (name, req) = s[14..].split_once(':')?;
    let (name, req) = (name.trim(), req.trim());
    (valid(name) && !req.is_empty()).then(|| (name.to_owned(), req.to_owned()))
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

    #[test]
    fn parse_run_and_save_workflow_commands() {
        assert_eq!(parse_run("run workflow daily"), Some(("daily".into(), vec![])));
        assert_eq!(parse_run("Run Workflow daily."), Some(("daily".into(), vec![])));
        assert_eq!(
            parse_run("run workflow send-mail with key=value; key2=value two"),
            Some(("send-mail".into(), vec!["key=value".into(), "key2=value two".into()]))
        );
        // Values containing `;` or `=` round-trip via JSON string quoting.
        let pairs = vec![
            ("a".into(), "one; two=three".into()),
            ("b".into(), "plain value".into()),
            ("c".into(), "has \"quotes\" and \\slash".into()),
        ];
        let cmd = format_run("my_wf", &pairs);
        assert_eq!(
            parse_run(&cmd),
            Some((
                "my_wf".into(),
                vec![
                    "a=one; two=three".into(),
                    "b=plain value".into(),
                    "c=has \"quotes\" and \\slash".into(),
                ]
            ))
        );
        // Phrases mentioning "run workflow" inside another sentence are not taken.
        assert_eq!(parse_run("how do I run workflow x"), None);
        assert_eq!(parse_run("tell me about run workflow x"), None);
        assert_eq!(parse_run("run workflow x and then quit"), None);
        // Save workflow command.
        assert_eq!(
            parse_save("save workflow daily-mail: open Notes and write hi"),
            Some(("daily-mail".into(), "open Notes and write hi".into()))
        );
        assert_eq!(parse_save("how do I save workflow x: open Notes"), None);
        assert_eq!(parse_save("save workflow bad name: open Notes"), None);
    }
}
