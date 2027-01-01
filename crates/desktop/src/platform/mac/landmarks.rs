//! These elements belong to the desktop, not the window that accepts commands.
use super::*;
use crate::engine::session::Area;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGGetDisplaysWithPoint(point: CGPoint, max: u32, displays: *mut u32, count: *mut u32) -> i32;
}

fn displayed((x,y): Point) -> bool {
    let (mut id, mut count) = (0, 0);
    unsafe { CGGetDisplaysWithPoint(CGPoint { x,y }, 1, &mut id, &mut count) == 0 && count != 0 }
}

fn system() -> Option<Element> {
    let raw = unsafe { AXUIElementCreateSystemWide() };
    (!raw.is_null()).then(|| Element(unsafe { CFType::wrap_under_create_rule(raw.cast()) }))
}

fn app(pid: i32) -> Option<Element> {
    let a = Element::app(pid)?;
    unsafe { AXUIElementSetMessagingTimeout(a.raw(), 0.15) };
    Some(a)
}

fn middle([x,y,w,h]: [f64;4]) -> Point { (x+w/2., y+h/2.) }

fn items(elements: impl IntoIterator<Item=Element>, role: &str, visible: impl Fn(Point) -> bool) -> Vec<Node> {
    let keys = CFArray::from_CFTypes(&["AXTitle","AXDescription","AXHelp","AXPosition","AXSize","AXHidden"].map(CFString::new));
    elements.into_iter().take(512).filter_map(|el| {
        let v = el.many(&keys, 6);
        if truth(&v[5]) { return None; }
        let pos: CGPoint = axvalue(&v[3], kAXValueTypeCGPoint)?;
        let size: CGPoint = axvalue(&v[4], kAXValueTypeCGSize)?;
        let rect = [pos.x, pos.y, size.x, size.y];
        if size.x < 2. || size.y < 2. || !displayed(middle(rect)) || !visible(middle(rect)) { return None; }
        let name = v[..3].iter().filter_map(text).find(|s| !s.trim().is_empty())?;
        Some(Node { rect: Some(rect), ..Node::new("", role, &name, "") })
    }).collect()
}

// Auto-hide can leave the last frames in AX even when the icons are gone. Check
// at their centres, without moving the mouse or changing the Dock's settings.
fn dock(sys: &Element) -> Result<Vec<Node>> {
    let pid = windows_of(0).into_iter().find(|w| w.name == "Dock").map(|w| w.pid).ok_or("I can't see the Dock.")?;
    let dock = app(pid).ok_or("I can't read the Dock.")?;
    let lists = dock.children().into_iter().filter(|e| e.string("AXRole").as_deref() == Some("AXList"));
    let mut icons = items(lists.flat_map(|l| l.children()), "icon", |(x,y)| sys.under(x,y).and_then(|e| e.pid()) == Some(pid));
    if icons.is_empty() { return Err("The Dock is hidden or unavailable.".into()); }
    let rect = icons.iter().filter_map(|n| n.rect).reduce(|[x,y,w,h],[a,b,c,d]| {
        [x.min(a), y.min(b), (x+w).max(a+c)-x.min(a), (y+h).max(b+d)-y.min(b)]
    });
    icons.push(Node { rect, ..Node::new("", "bar", "Dock", "") });
    Ok(icons)
}

fn menu(sys: &Element) -> Vec<Node> {
    let mut out = vec![];
    let mut pids = std::collections::HashSet::new();
    let wins = window_list();
    let front = frontmost();
    for pid in front.into_iter().chain(wins.iter().filter(|w| (24..=29).contains(&w.layer)).map(|w| w.pid)) {
        if !pids.insert(pid) { continue; }
        let Some(owner) = app(pid) else { continue };
        for attr in ["AXMenuBar", "AXExtrasMenuBar"] {
            if attr == "AXMenuBar" && Some(pid) != front { continue; }
            let Some(bar) = owner.get(attr).and_then(Element::from) else { continue };
            let mut entries = items(bar.children(), "menu", |(x,y)| sys.under(x,y).is_some_and(|e| {
                e.string("AXRole").as_deref() == Some("AXMenuBarItem") || e.pid() == Some(pid) && attr == "AXExtrasMenuBar"
            }));
            if !entries.is_empty() && attr == "AXMenuBar" {
                out.push(Node { rect: bar.rect(), ..Node::new("", "bar", "Menu bar", "") });
            }
            out.append(&mut entries);
        }
    }
    out
}

fn desktop(sys: &Element) -> Vec<Node> {
    // Include the desktop layers normally excluded from the window list. Only walk
    // the icon groups, never an open folder's windows or their off-screen contents.
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for w in windows_of(1).into_iter().filter(|w| w.layer < 0 && seen.insert(w.pid)) {
        let Some(owner) = app(w.pid) else { continue };
        let mut stack = owner.children();
        let mut icons = vec![];
        for _ in 0..1024 {
            let Some(el) = stack.pop() else { break };
            match el.string("AXRole").as_deref() {
                Some("AXGroup" | "AXScrollArea" | "AXList" | "AXLayoutArea") => stack.extend(el.children()),
                Some("AXImage" | "AXIcon" | "AXButton") => icons.push(el),
                _ => {}
            }
        }
        out.extend(items(icons, "icon", |(x,y)| sys.under(x,y).is_some_and(|e| {
            e.pid() == Some(w.pid) && e.get("AXWindow").and_then(Element::from).is_none()
        })));
    }
    out
}

// Read exposed parts of other windows locally. No attachment, web enablement
// or screenshot of another app. A covered control isn't a place to point.
fn other_windows(desk: &Native) -> Vec<Node> {
    let before = Instant::now() + Duration::from_millis(180);
    let current = desk.front_window().map(|w| w.number);
    let all = window_list();
    let mut out = vec![];
    for (i,w) in all.iter().enumerate() {
        if Instant::now() >= before { break; }
        if w.layer != 0 || current == Some(w.number) || is_openfall(&w.name) || w.rect[2] < 2. || w.rect[3] < 2. { continue; }
        let [x,y,width,height] = w.rect;
        let above = || all[..i].iter().filter(|u| u.layer >= 0 && !passes_clicks(u));
        if above().any(|u| contains(&u.rect,x,y) && contains(&u.rect,x+width-1.,y+height-1.)) { continue; }
        let Some(owner) = app(w.pid) else { continue };
        let visible = |r| {
            let (x,y) = middle(r);
            contains(&w.rect,x,y) && !above().any(|u| contains(&u.rect,x,y)) && displayed((x,y))
        };
        let window = owner.elements("AXWindows").into_iter().find(|e| {
            e.rect().is_some_and(|r| r.iter().zip(w.rect).all(|(a,b)| (a-b).abs() < 2.))
        });
        if let Some(window) = window {
            tree::visible_names(window, before, &visible, &mut out);
        }
    }
    out
}

pub(super) fn read(desk: &Native, area: Area) -> Result<Vec<Node>> {
    doctor()?;
    let sys = system().ok_or("I can't read the screen.")?;
    match area {
        Area::Dock => dock(&sys),
        Area::Menu => Ok(menu(&sys)),
        Area::Desktop => Ok(desktop(&sys)),
        Area::Screen => Ok(other_windows(desk)),
    }
}

pub(super) fn exposed(desk: &Native, at: Point) -> bool { displayed(at) && desk.on_top(at) }
