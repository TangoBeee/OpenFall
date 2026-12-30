use super::*;
use crate::platform::arrange::{adjusted, near, plan, request, Entry, Layout, Rect};
pub(super) use crate::platform::arrange::Placement;

// AppKit excludes the menu and Dock. AX measures down from the primary screen.
fn screens() -> Option<Vec<Rect>> {
    use objc2::{msg_send, runtime::{AnyClass, AnyObject}};
    use objc2_foundation::NSRect;
    unsafe {
        let class = AnyClass::get(c"NSScreen")?;
        let list: *mut AnyObject = msg_send![class, screens];
        if list.is_null() { return None; }
        let count: usize = msg_send![list, count];
        let mut top = 0.;
        let mut out = vec![];
        for i in 0..count {
            let display: *mut AnyObject = msg_send![list, objectAtIndex: i];
            if i == 0 {
                let frame: NSRect = msg_send![display, frame];
                top = frame.size.height;
            }
            let r: NSRect = msg_send![display, visibleFrame];
            out.push([r.origin.x, top - r.origin.y - r.size.height, r.size.width, r.size.height]);
        }
        Some(out)
    }
}

pub(super) fn run(desk: &Native, words: &str, gate: &dyn Gate, adjust: Option<(Placement, f64)>) -> Option<Result<(String, Option<Placement>)>> {
    let words = words.trim().trim_end_matches('.').to_lowercase();
    let layout = if adjust.is_some() { Layout::Full } else { request(&words)? };
    // The app's own menu does it.
    if matches!(layout, Layout::Away(_)) { return None; }
    let wins: Vec<_> = window_list().into_iter().filter(|w| w.layer == 0 && w.pid != std::process::id() as i32 && w.rect[2] > 0. && w.rect[3] > 0.).collect();
    if matches!(layout, Layout::Full | Layout::Other(_) | Layout::Single { app: None, .. } | Layout::Away(None)) && adjust.is_none() && frontmost()? != wins.first()?.pid { return None; }
    if matches!(layout, Layout::Full | Layout::Other(_) | Layout::Single { app: None, .. } | Layout::Away(None)) && adjust.is_none() && desk.app.is_some() {
        desk.confirm_identity().ok()?;
        if desk.front_window()?.number != wins.first()?.number || !near(desk.window()?.rect()?, wins[0].rect) { return None; }
    }
    let entries: Vec<_> = wins.iter().map(|w| Entry { name: w.name.clone(), title: w.title.clone(), number: w.number, rect: w.rect }).collect();
    let mut jobs = vec![];
    let planned = match adjust {
        Some((p, f)) => {
            let i = entries.iter().position(|w| w.number == p.number)?;
            vec![(i, adjusted(p, f, &entries[i], &screens()?)?)]
        }
        None => plan(layout, &entries, &screens()?)?,
    };
    let placed_window = (planned.len() == 1).then(|| wins[planned[0].0].number);
    for (i, target) in planned {
        let win = &wins[i];
        if crate::keep_out::rules().app(&win.name).is_err() { return Some(Err(crate::keep_out::BLOCKED.into())); }
        let mut matches = Element::app(win.pid)?.elements("AXWindows").into_iter().filter(|e| e.rect().is_some_and(|r| near(r, win.rect)));
        let e = matches.next()?;
        if matches.next().is_some() || e.string("AXSubrole")? != "AXStandardWindow" || !e.settable("AXPosition") || !e.settable("AXSize") { return None; }
        jobs.push((e, win.rect, target));
    }
    Some((|| {
        gate.settle()?;
        for (e, old, [x, y, w, h]) in &jobs {
            gate.check()?;
            if !e.rect().is_some_and(|r| near(r, *old)) { return Err("A window moved during arrangement.".into()); }
            for (key, kind, pair) in [("AXSize", kAXValueTypeCGSize, [*w, *h]), ("AXPosition", kAXValueTypeCGPoint, [*x, *y]), ("AXSize", kAXValueTypeCGSize, [*w, *h])] {
                unsafe {
                    let v = AXValueCreate(kind, pair.as_ptr().cast());
                    if v.is_null() || e.set(key, &CFType::wrap_under_create_rule(v.cast())) != 0 { return Err("A window refused the new layout.".into()); }
                }
            }
        }
        if jobs.iter().any(|(e, _, target)| !e.rect().is_some_and(|r| near(r, *target))) { return Err("Could not verify every window's position and size.".into()); }
        Ok(if jobs.len() == 1 {
            ("Window placed.".into(), Some(Placement { number: placed_window.unwrap_or(wins[0].number), before: jobs[0].1, after: jobs[0].2 }))
        } else { (format!("Arranged {} windows.", jobs.len()), None) })
    })())
}
