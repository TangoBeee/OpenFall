use super::*;

type Rect = [f64; 4];

enum Layout<'a> { Pair(&'a str, &'a str), Tile, Full, Other(Option<usize>) }

fn request(words: &str) -> Option<Layout<'_>> {
    Some(match words {
        "tile these windows" | "tile all windows" => Layout::Tile,
        "make this window full size" | "maximize this window" => Layout::Full,
        "move this to the other screen" | "move this window to the other screen" => Layout::Other(None),
        _ if words.starts_with("move this to screen ") => Layout::Other(Some(words.strip_prefix("move this to screen ")?.parse::<usize>().ok()?.checked_sub(1)?)),
        _ => {
            let (a,b) = words.strip_prefix("put ")?.strip_suffix(" right")?.split_once(" left and ")?;
            Layout::Pair(a,b)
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
    let ids = match layout {
        Layout::Pair(a,b) => {
            let (i,j) = (named(a)?, named(b)?);
            if i == j { return None; }
            vec![i,j]
        }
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

pub(super) fn run(desk: &Native, words: &str, gate: &dyn Gate) -> Option<Result<String>> {
    let words = words.trim().trim_end_matches('.').to_lowercase();
    let layout = request(&words)?;
    let wins: Vec<_> = window_list().into_iter().filter(|w| w.layer == 0 && w.pid != std::process::id() as i32 && w.rect[2] > 0. && w.rect[3] > 0.).collect();
    if matches!(layout, Layout::Full | Layout::Other(_)) && frontmost()? != wins.first()?.pid { return None; }
    if matches!(layout, Layout::Full | Layout::Other(_)) && desk.app.is_some() {
        desk.confirm_identity().ok()?;
        if desk.front_window()?.number != wins.first()?.number || !near(desk.window()?.rect()?, wins[0].rect) { return None; }
    }
    let mut jobs = vec![];
    for (i,target) in plan(layout,&wins,&screens()?)? {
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
        Ok(if jobs.len() == 1 { "Window placed.".into() } else { format!("Arranged {} windows.", jobs.len()) })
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
    wins[2].title = "Elm".into();
    assert!(plan(request("put elm left and oak right").unwrap(),&wins,&screens).is_none());
}
pub(in crate::platform) fn recognizes(words: &str) -> bool { request(words).is_some() }
