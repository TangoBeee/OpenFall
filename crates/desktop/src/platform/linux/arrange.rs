use super::*;
use crate::platform::arrange::{adjusted, near, plan, request, Entry, Layout};
pub(super) use crate::platform::arrange::Placement;

pub(super) fn run(desk: &Native, words: &str, gate: &dyn Gate, adjust: Option<(Placement, f64)>) -> Option<Result<(String, Option<Placement>)>> {
    let words = words.trim().trim_end_matches('.').to_lowercase();
    let layout = if adjust.is_some() { Layout::Full } else { request(&words)? };
    if wayland() {
        return matches!(layout, Layout::Pair(..)).then(|| Err("This Wayland desktop cannot place two windows by code.".into()));
    }
    let (active, wins) = x11::arrange_windows()?;
    let aliases = if let Layout::Pair(a, b) = layout { vec![(a, also_called(a)), (b, also_called(b))] } else { vec![] };
    if wins.is_empty() { return None; }
    if matches!(layout, Layout::Full | Layout::Other(_) | Layout::Single { app: None, .. } | Layout::Away(None)) && adjust.is_none() {
        if active != Some(wins[0].0) { return None; }
        if desk.win.is_some() {
            desk.confirm_identity().ok()?;
        }
    }
    let away = matches!(layout, Layout::Away(_));
    let entries: Vec<Entry> = wins.iter().map(|(id, _, name, title, rect)| Entry {
        name: aliases.iter().find(|(_, names)| names.iter().any(|n| name.eq_ignore_ascii_case(n))).map_or_else(|| name.clone(), |(app, _)| (*app).into()),
        title: title.clone(),
        number: *id,
        rect: *rect,
    }).collect();
    let area = x11::work_areas()?;
    let planned = match adjust {
        Some((p, f)) => {
            let i = entries.iter().position(|w| w.number == p.number)?;
            vec![(i, adjusted(p, f, &entries[i], &area)?)]
        }
        None => plan(layout, &entries, &area)?,
    };
    let mut jobs = Vec::with_capacity(planned.len());
    for (i, target) in planned {
        let (id, _, name, _, old) = &wins[i];
        if crate::keep_out::rules().app(name).is_err() {
            return Some(Err(crate::keep_out::BLOCKED.into()));
        }
        jobs.push((*id, *old, target));
    }
    Some((|| {
        gate.settle()?;
        if away {
            for &(id, ..) in &jobs {
                gate.check()?;
                if !x11::minimize(id) { return Err("The window did not go away.".into()); }
            }
            return Ok(("Minimized it 👍".into(), None));
        }
        let mover = x11::Mover::new().ok_or("A window refused the new layout.")?;
        for &(id, old, target) in &jobs {
            gate.check()?;
            if !mover.outer_rect(id).is_some_and(|r| near(r, old)) {
                return Err("A window moved during arrangement.".into());
            }
            let Some(after) = mover.move_resize(id, target) else {
                return Err("A window refused the new layout.".into());
            };
            if !rect_fits(after, target) {
                return Err("Could not verify every window's position and size.".into());
            }
        }
        Ok(if jobs.len() == 1 {
            let (id, before, after) = jobs[0];
            ("Window placed.".into(), Some(Placement { number: id, before, after }))
        } else {
            (format!("Arranged {} windows.", jobs.len()), None)
        })
    })())
}
