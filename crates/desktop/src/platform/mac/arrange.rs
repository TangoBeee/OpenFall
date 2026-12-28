use super::*;
use crate::agent::early_arrange::Place;
pub(super) use crate::engine::session::repeat::Placement;

type Rect = [f64; 4];

enum Layout<'a> { Pair(&'a str, &'a str), Single { app: Option<&'a str>, place: Place }, Tile, Full, Other(Option<usize>) }

fn request(words: &str) -> Option<Layout<'_>> {
    Some(match words {
        "tile these windows" | "tile all windows" => Layout::Tile,
        "make this window full size" | "maximize this window" => Layout::Full,
        "move this to the other screen" | "move this window to the other screen" => Layout::Other(None),
        _ if words.starts_with("move this to screen ") => Layout::Other(Some(words.strip_prefix("move this to screen ")?.parse::<usize>().ok()?.checked_sub(1)?)),
        _ => {
            if let Some((a, b)) = words.strip_prefix("put ").and_then(|s| s.strip_suffix(" right")).and_then(|s| s.split_once(" left and ")) {
                return Some(Layout::Pair(a, b));
            }
            if let Some(app) = words.strip_prefix("maximize ").or_else(|| words.strip_prefix("maximise ")) {
                if !app.is_empty() && !matches!(app, "this" | "this window" | "it") {
                    return Some(Layout::Single { app: Some(app), place: Place::Full });
                }
            }
            if let Some(rest) = ["put ", "move ", "place ", "snap ", "tile "].iter().find_map(|v| words.strip_prefix(v)) {
                for sep in [" to the ", " on the ", " in the ", " to ", " on ", " in "] {
                    if let Some((target, place_raw)) = rest.rsplit_once(sep) {
                        if Place::is_only_a_place(place_raw) {
                            let place = Place::parse(place_raw)?;
                            let app = (!matches!(target, "this" | "this window")).then_some(target);
                            if app.is_none_or(|a| !a.is_empty() && a != "it") {
                                return Some(Layout::Single { app, place });
                            }
                        }
                    }
                }
                for suffix in [" top left", " top right", " bottom left", " bottom right", " left", " right", " top", " bottom", " full"] {
                    if let Some(target) = rest.strip_suffix(suffix) {
                        let place = Place::parse(suffix)?;
                        let app = (!matches!(target, "this" | "this window")).then_some(target);
                        if app.is_none_or(|a| !a.is_empty() && a != "it") {
                            return Some(Layout::Single { app, place });
                        }
                    }
                }
            }
            return None;
        }
    })
}

fn plan(layout: Layout, windows: &[Win], screens: &[Rect]) -> Option<Vec<(usize, Rect)>> {
    let screen = |[x,y,w,h]: Rect| screens.iter().position(|&[l,t,a,b]| (l..l+a).contains(&(x+w/2.)) && (t..t+b).contains(&(y+h/2.)));
    let named = |name: &str| {
        if name.is_empty() { return None; }
        let mut found = windows.iter().enumerate().filter(|(_,w)| w.name.to_lowercase() == name || w.title.to_lowercase() == name);
        let i = found.next()?.0;
        found.next().is_none().then_some(i)
    };
    if let Layout::Single { app, place } = layout {
        let i = match app { Some(a) => named(a)?, None => 0 };
        let here = screen(windows.get(i)?.rect)?;
        return Some(vec![(i, place.frame(*screens.get(here)?))]);
    }
    let ids = match layout {
        Layout::Pair(a,b) => {
            let (i,j) = (named(a)?, named(b)?);
            if i == j { return None; }
            vec![i,j]
        }
        Layout::Single { .. } => unreachable!(),
        Layout::Tile if (2..=12).contains(&windows.len()) => (0..windows.len()).collect(),
        Layout::Tile => return None,
        _ => vec![0],
    };
    let rect = windows.get(ids[0])?.rect;
    let here = screen(rect)?;
    if let Layout::Other(to) = layout {
        let index = match to { Some(i) if i != here => i, None if screens.len() == 2 => 1-here, _ => return None };
        let [x,y,w,h] = *screens.get(index)?;
        return Some(vec![(0,[x,y,w.min(rect[2]),h.min(rect[3])])]);
    }
    let mut out = vec![];
    for (s,&[x,y,w,h]) in screens.iter().enumerate() {
        let group: Vec<_> = ids.iter().copied().filter(|&i| if matches!(layout, Layout::Tile) { screen(windows[i].rect) == Some(s) } else { s == here }).collect();
        let cols = (group.len() as f64).sqrt().ceil() as usize;
        for (n,&i) in group.iter().enumerate() {
            let a = (w / cols as f64).floor();
            let b = (h / group.len().div_ceil(cols) as f64).floor();
            out.push((i,[x+(n%cols) as f64*a,y+(n/cols) as f64*b,a,b]));
        }
    }
    (out.len() == ids.len()).then_some(out)
}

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
            out.push([r.origin.x,top-r.origin.y-r.size.height,r.size.width,r.size.height]);
        }
        Some(out)
    }
}

fn near(a: Rect, b: Rect) -> bool { a.into_iter().zip(b).all(|(x,y)| (x-y).abs() <= 2.) }

fn adjusted(p: Placement, factor: f64, win: &Win, screens: &[Rect]) -> Option<Rect> {
    if win.number != p.number || !near(win.rect, p.after) { return None; }
    let r = std::array::from_fn(|i| (p.after[i] + factor * (p.after[i] - p.before[i])).round());
    let [x,y,w,h] = r;
    (w > 0. && h > 0. && !near(r, win.rect) && screens.iter().any(|&[l,t,a,b]| x >= l && y >= t && x+w <= l+a && y+h <= t+b)).then_some(r)
}

pub(super) fn run(desk: &Native, words: &str, gate: &dyn Gate, adjust: Option<(Placement, f64)>) -> Option<Result<(String, Option<Placement>)>> {
    let words = words.trim().trim_end_matches('.').to_lowercase();
    let layout = if adjust.is_some() { Layout::Full } else { request(&words)? };
    let wins: Vec<_> = window_list().into_iter().filter(|w| w.layer == 0 && w.pid != std::process::id() as i32 && w.rect[2] > 0. && w.rect[3] > 0.).collect();
    if matches!(layout, Layout::Full | Layout::Other(_) | Layout::Single { app: None, .. }) && adjust.is_none() && frontmost()? != wins.first()?.pid { return None; }
    if matches!(layout, Layout::Full | Layout::Other(_) | Layout::Single { app: None, .. }) && adjust.is_none() && desk.app.is_some() {
        desk.confirm_identity().ok()?;
        if desk.front_window()?.number != wins.first()?.number || !near(desk.window()?.rect()?, wins[0].rect) { return None; }
    }
    let mut jobs = vec![];
    let planned = match adjust {
        Some((p,f)) => {
            let i = wins.iter().position(|w| w.number == p.number)?;
            vec![(i,adjusted(p,f,&wins[i],&screens()?)?)]
        }
        None => plan(layout,&wins,&screens()?)?,
    };
    let placed_window = (planned.len() == 1).then(|| wins[planned[0].0].number);
    for (i,target) in planned {
        let win = &wins[i];
        let mut matches = Element::app(win.pid)?.elements("AXWindows").into_iter().filter(|e| e.rect().is_some_and(|r| near(r,win.rect)));
        let e = matches.next()?;
        if matches.next().is_some() || e.string("AXSubrole")? != "AXStandardWindow" || !e.settable("AXPosition") || !e.settable("AXSize") { return None; }
        jobs.push((e,win.rect,target));
    }
    Some((|| {
        gate.settle()?;
        for (e,old,[x,y,w,h]) in &jobs {
            gate.check()?;
            if !e.rect().is_some_and(|r| near(r,*old)) { return Err("A window moved during arrangement.".into()); }
            for (key,kind,pair) in [("AXSize",kAXValueTypeCGSize,[*w,*h]),("AXPosition",kAXValueTypeCGPoint,[*x,*y]),("AXSize",kAXValueTypeCGSize,[*w,*h])] {
                unsafe {
                    let v = AXValueCreate(kind,pair.as_ptr().cast());
                    if v.is_null() || e.set(key,&CFType::wrap_under_create_rule(v.cast())) != 0 { return Err("A window refused the new layout.".into()); }
                }
            }
        }
        if jobs.iter().any(|(e,_,target)| !e.rect().is_some_and(|r| near(r,*target))) { return Err("Could not verify every window's position and size.".into()); }
        Ok(if jobs.len() == 1 {
            ("Window placed.".into(), Some(Placement { number: placed_window.unwrap_or(wins[0].number), before: jobs[0].1, after: jobs[0].2 }))
        } else { (format!("Arranged {} windows.", jobs.len()), None) })
    })())
}

#[test]
fn arrange_named() {
    let screens = [[-900.,0.,900.,600.],[0.,0.,1200.,800.]];
    let mut wins: Vec<_> = ["Oak","Elm","Ash"].into_iter().map(|name| Win { pid: 1, name:name.into(), title:String::new(), layer:0, number:1, rect:[10.,10.,400.,300.] }).collect();
    let run = |s| plan(request(s).unwrap(),&wins,&screens).unwrap();
    assert_eq!(run("put elm left and oak right"),[(1,[0.,0.,600.,800.]),(0,[600.,0.,600.,800.])]);
    assert_eq!(run("move this to the other screen")[0].1,[-900.,0.,400.,300.]);
    assert_eq!(run("move this to screen 1")[0].1,[-900.,0.,400.,300.]);
    assert!(request("make it full size").is_none());
    assert_eq!(run("maximize this window")[0].1,screens[1]);
    assert_eq!(run("tile these windows")[2].1,[0.,400.,600.,400.]);
    assert_eq!(run("put elm left"),[(1,[0.,0.,600.,800.])]);
    assert_eq!(run("put oak top right"),[(0,[600.,0.,600.,400.])]);
    assert_eq!(run("maximize elm"),[(1,[0.,0.,1200.,800.])]);
    wins[2].title = "Elm".into();
    assert!(plan(request("put elm left and oak right").unwrap(),&wins,&screens).is_none());
}
pub(in crate::platform) fn recognizes(words: &str) -> bool { request(words).is_some() }

#[test]
fn followup_window() {
    let screens = [[0.,0.,1200.,800.]];
    let p = Placement { number: 1, before: [100.,100.,600.,400.], after: screens[0] };
    let mut w = Win { pid: 1, name:"Elm".into(), title:String::new(), layer:0, number:1, rect:p.after };
    assert_eq!(adjusted(p,-1.,&w,&screens), Some(p.before));
    assert_eq!(adjusted(p,-0.5,&w,&screens), Some([50.,50.,900.,600.]));
    assert_eq!(adjusted(p,1.,&w,&screens), None);
    w.number = 2;
    assert_eq!(adjusted(p,-1.,&w,&screens), None);
}
