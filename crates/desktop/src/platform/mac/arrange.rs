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

pub(super) fn has_window(app: &str) -> bool {
    window_list().into_iter().filter(|w| w.layer == 0 && w.name.eq_ignore_ascii_case(app)).any(|w| Element::app(w.pid).is_some_and(|a|
        a.elements("AXWindows").iter().any(|e| e.string("AXSubrole").as_deref() == Some("AXStandardWindow"))))
}

/// A window in full screen has a desktop of its own and no halves: it comes back from there first.
fn leave_full_screen(app: &str, gate: &dyn Gate) -> Result<()> {
    let Some((pid, owner)) = apps::open_now(app) else { return Ok(()) };
    let Some(win) = Element::app(pid).and_then(|a| Element::from(a.get("AXMainWindow").or_else(|| a.get("AXFocusedWindow"))?)) else { return Ok(()) };
    if !win.is("AXFullScreen") { return Ok(()); }
    crate::keep_out::rules().app(&owner)?;
    gate.check()?;
    win.set("AXFullScreen", &core_foundation::boolean::CFBoolean::false_value().as_CFType());
    // It shrinks and slides over: there when it stands still among the others.
    let (begun, mut before) = (std::time::Instant::now(), None);
    while begun.elapsed().as_millis() < 3000 {
        gate.sleep(std::time::Duration::from_millis(120))?;
        let now = win.rect().filter(|r| !win.is("AXFullScreen") && window_list().iter().any(|w| w.pid == pid && w.layer == 0 && near(w.rect, *r)));
        if now.is_some() && now == before { break; }
        before = now;
    }
    Ok(())
}

pub(super) fn run(desk: &Native, words: &str, gate: &dyn Gate, adjust: Option<(Placement, f64)>) -> Option<Result<(String, Option<Placement>)>> {
    let words = words.trim().trim_end_matches('.').to_lowercase();
    let layout = if adjust.is_some() { Layout::Full } else { request(&words)? };
    // The app's own menu does it.
    if matches!(layout, Layout::Away(_)) { return None; }
    if let (None, Layout::Pair(..) | Layout::Single { app: Some(_), place: crate::agent::early_arrange::Place::Left | crate::agent::early_arrange::Place::Right }) = (&adjust, &layout) {
        for app in crate::platform::arrange::named_apps(&words) { if let Err(e) = leave_full_screen(app, gate) { return Some(Err(e)); } }
    }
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
    let planned_count = planned.len();
    for (i, target) in planned {
        let win = &wins[i];
        if crate::keep_out::rules().app(&win.name).is_err() { return Some(Err(crate::keep_out::BLOCKED.into())); }
        let mut matches: Vec<_> = Element::app(win.pid)?.elements("AXWindows").into_iter().filter(|e| e.rect().is_some_and(|r| near(r, win.rect))).collect();
        // Another one of its windows may stand just there on another desktop: the main one is meant.
        if matches.len() > 1 { matches.retain(|e| e.is("AXMain")); }
        if matches.len() != 1 { return None; }
        let e = matches.remove(0);
        if e.is("AXFullScreen") { return None; }
        if e.string("AXSubrole")? != "AXStandardWindow" || !e.settable("AXPosition") { return None; }
        // One that has a single size, as a calculator has, is only moved.
        let sized = e.settable("AXSize");
        if !sized && planned_count == 1 { return None; }
        jobs.push((e, win.rect, if sized { target } else { [target[0], target[1], win.rect[2], win.rect[3]] }));
    }
    Some((|| {
        gate.settle()?;
        for (e, old, _) in &jobs {
            if !e.rect().is_some_and(|r| near(r, *old)) { return Err("A window moved during arrangement.".into()); }
        }
        // In a pair, an app may keep to its smallest or largest size: what counts is that it stands at its place.
        let there = |r: Rect, t: Rect| near(r, t) || jobs.len() == 2 && (r[0] - t[0]).abs() <= 2. && (r[1] - t[1]).abs() <= 2.;
        let place = |(e, _, [x, y, w, h]): &(Element, Rect, Rect)| -> Result<()> {
            gate.check()?;
            for (key, kind, pair) in [("AXSize", kAXValueTypeCGSize, [*w, *h]), ("AXPosition", kAXValueTypeCGPoint, [*x, *y]), ("AXSize", kAXValueTypeCGSize, [*w, *h])] {
                unsafe {
                    let v = AXValueCreate(kind, pair.as_ptr().cast());
                    if v.is_null() || e.set(key, &CFType::wrap_under_create_rule(v.cast())) != 0 && !(key == "AXSize" && jobs.len() == 2) { return Err("A window refused the new layout.".into()); }
                }
            }
            Ok(())
        };
        for job in &jobs { place(job)?; }
        // Some apps answer late, or miss it while they are still opening a window: they are told again.
        let begun = std::time::Instant::now();
        let mut again = 0;
        while let Some(late) = jobs.iter().find(|(e, _, target)| !e.rect().is_some_and(|r| there(r, *target))) {
            if begun.elapsed().as_millis() > 900 { return Err("Could not verify every window's position and size.".into()); }
            std::thread::sleep(std::time::Duration::from_millis(30));
            if begun.elapsed().as_millis() / 200 > again { again += 1; place(late)?; }
        }
        Ok(if jobs.len() == 1 {
            ("Window placed.".into(), Some(Placement { number: placed_window.unwrap_or(wins[0].number), before: jobs[0].1, after: jobs[0].2 }))
        } else { (format!("Arranged {} windows.", jobs.len()), None) })
    })())
}
