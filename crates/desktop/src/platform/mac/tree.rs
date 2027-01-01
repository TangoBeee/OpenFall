//! Reading the attached window's accessibility tree into nodes.
use super::{rules::*, *};
use crate::engine::session::{Truncation, MANY};
use std::collections::HashSet;

const KEYS: [&str; 13] = [
    "AXRole", "AXSubrole", "AXTitle", "AXDescription", "AXValue", "AXPosition", "AXSize", "AXFocused",
    "AXPlaceholderValue", "AXEnabled", "AXHelp", "AXURL", "AXSelected",
];
const ACTIONABLE: [&str; 17] = [
    "button", "link", "textfield", "textarea", "searchfield", "combobox", "checkbox", "switch", "radio", "tab", "popup",
    "menubutton", "menuitem", "slider", "datefield", "stepper", "colorwell",
];

/// One element's attributes, parsed.
struct Raw {
    role: String,
    kind: &'static str,
    rect: Option<[f64; 4]>,
    name: String,
    value: String,
    enabled: bool,
    focused: bool,
    selected: bool,
    editable: bool,
    secure: bool,
    window_frame: bool,
    layer: Option<&'static str>,
}
impl Raw {
    fn parse(v: &[Option<CFType>]) -> Option<Self> {
        let role = text(&v[0])?;
        let subrole = text(&v[1]);
        let pos: Option<CGPoint> = axvalue(&v[5], kAXValueTypeCGPoint);
        let size: Option<CGPoint> = axvalue(&v[6], kAXValueTypeCGSize);
        let kind = simple_role(&role, subrole.as_deref());
        let value = text(&v[4]).unwrap_or_default();
        let value = crate::platform::held(kind, &value).map_or(value, String::from);
        // Firefox gives the address of a link as its value, the others apart from it.
        let value = if kind == "link" { address(&v[11]).unwrap_or(value) } else { value };
        let editable = matches!(kind, "textfield" | "textarea" | "searchfield" | "combobox" | "datefield");
        let mut name = name_from(text(&v[2]), text(&v[3]), (kind != "text").then(|| text(&v[10])).flatten());
        if kind == "text" && name.is_empty() {
            name = value.trim().to_owned();
        }
        if editable && name.is_empty() {
            name = text(&v[8]).unwrap_or_default();
        }
        Some(Self {
            secure: role == "AXSecureTextField" || subrole.as_deref() == Some("AXSecureTextField"),
            // The window's own close / minimize / zoom / full-screen buttons: never page controls.
            window_frame: matches!(subrole.as_deref(), Some("AXCloseButton" | "AXMinimizeButton" | "AXZoomButton" | "AXFullScreenButton")),
            layer: layer_of(&role, subrole.as_deref()),
            role,
            kind,
            rect: pos.zip(size).map(|(p, s)| [p.x, p.y, s.x, s.y]),
            name,
            value,
            enabled: v[9].is_none() || truth(&v[9]),
            focused: truth(&v[7]),
            selected: truth(&v[12]),
            editable,
        })
    }
    fn leaf(&self) -> bool {
        self.kind == "text" || self.kind == "image" || self.actionable()
    }
    fn actionable(&self) -> bool {
        ACTIONABLE.contains(&self.kind)
    }
}

/// The windows of a program that lie exactly there, whatever is in front: one, or several on top of each other.
pub(super) fn watched(pid: i32, rect: [f64; 4], title: &str) -> Vec<Element> {
    let Some(app) = Element::app(pid) else { return vec![] };
    unsafe { AXUIElementSetMessagingTimeout(app.raw(), 0.3) };
    let mut there: Vec<_> = app.elements("AXWindows").into_iter()
        .filter(|e| e.rect().is_some_and(|r| r.iter().zip(rect).all(|(a, b)| (a - b).abs() < 3.))).collect();
    if there.len() > 1 && there.iter().any(|e| e.string("AXTitle").as_deref() == Some(title)) {
        there.retain(|e| e.string("AXTitle").as_deref() == Some(title));
    }
    there
}
/// Where the password fields of such a window are. None: it cannot be told, so no picture may go out.
pub(super) fn secret_fields(pid: i32, rect: [f64; 4], title: &str) -> Option<Vec<[f64; 4]>> {
    let mut stack = watched(pid, rect, title);
    if stack.is_empty() { return None; }
    let (_, most, time) = budget(true);
    let (keys, until, mut seen, mut out) = (CFArray::from_CFTypes(&KEYS.map(CFString::new)), Instant::now() + time, 0, vec![]);
    while let Some(el) = stack.pop() {
        seen += 1;
        if seen > most || Instant::now() > until { break; }
        if Raw::parse(&el.many(&keys, KEYS.len())).is_some_and(|raw| raw.secure) { out.push(el.rect()?); continue; }
        stack.extend(el.children());
    }
    Some(out)
}

pub(super) fn recording_site(pid: i32, rect: [f64; 4], title: &str) -> Option<String> {
    let roots = watched(pid, rect, title);
    let [root] = roots.as_slice() else { return None };
    root.string("AXDocument").filter(|url| !url.is_empty())
}

pub(super) fn visible_names(window: Element, until: Instant, visible: &dyn Fn([f64;4]) -> bool, out: &mut Vec<Node>) {
    let keys = CFArray::from_CFTypes(&KEYS.map(CFString::new));
    let mut stack = vec![window];
    while let Some(el) = stack.pop() {
        if Instant::now() >= until || out.len() >= crate::engine::session::LIMIT { break; }
        let Some(raw) = Raw::parse(&el.many(&keys, KEYS.len())) else { continue };
        if raw.secure { continue; }
        if !raw.leaf() { stack.extend(el.children()); }
        if raw.name.is_empty() || !raw.rect.is_some_and(visible) { continue; }
        out.push(Node { rect: raw.rect, ..Node::new("", raw.kind, &raw.name, "") });
    }
}

/// Tells an element from all others of its app.
fn number(el: &Element) -> usize { unsafe { CFHash(el.0.as_CFTypeRef()) } }

fn node_of(el: &Element, raw: &Raw, web: bool, layer: Option<&'static str>) -> Node {
    let key = format!("{}:{}", number(el), raw.role);
    // The value of a heading is its level. Behind "Delhi, sunny" a 3 reads like the temperature.
    let mut n = Node::new(key, raw.kind, &raw.name, if matches!(raw.kind, "text" | "heading") { "" } else { &raw.value });
    // A number field of a page is written into like any other. Some browsers say "nan" of an empty
    // one and of each part of a date, and tell what stands there in words.
    if raw.kind == "stepper" && n.value.trim().eq_ignore_ascii_case("nan") { n.value = el.string("AXValueDescription").unwrap_or_default(); }
    let writes = raw.editable || web && raw.kind == "stepper" && el.settable("AXValue");
    n.click = !writes && !matches!(raw.kind, "text" | "heading" | "image");
    n.edit = writes && (web || el.settable("AXValue"));
    n.focused = raw.focused;
    n.selected = raw.selected;
    n.enabled = raw.enabled;
    n.layer = layer;
    n.rect = raw.rect;
    n
}

#[derive(Clone, Copy)]
struct Ctx {
    web: bool,
    layer: Option<&'static str>,
}

/// The box an element is in: its number, what of the window is seen of it, and how far down what is
/// in it may hang.
#[derive(Clone, Copy)]
struct Within {
    number: usize,
    view: [f64; 4],
    end: f64,
}

/// A box that is out of view, and how many rows come before it.
#[derive(Clone)]
struct Away {
    el: Element,
    cx: Ctx,
    within: Within,
    at: usize,
}

/// First static text (or image description) within a few levels below a control.
fn descendant_label(el: &Element, depth: usize) -> Option<String> {
    for c in el.children() {
        let role = c.string("AXRole").unwrap_or_default();
        let text = c.string("AXValue").or_else(|| c.string("AXTitle"));
        let desc = c.string("AXDescription").or_else(|| c.string("AXTitle"));
        if let Some(s) = child_label(&role, text.as_deref(), desc.as_deref()) {
            return Some(s);
        }
        if depth > 1 {
            if let Some(s) = descendant_label(&c, depth - 1) {
                return Some(s);
            }
        }
    }
    None
}

/// A small box with a name of its own, and nothing in it that can be read or used by itself: so
/// pages report the tools of a drawing app and the icons of an editor's bar. It is a button to
/// everyone who looks at it. Outside of pages it also has to say that it can be pressed.
fn icon(el: &Element, raw: &Raw, web: bool, kids: &[Element]) -> bool {
    raw.role == "AXGroup" && !raw.name.is_empty() && raw.enabled && raw.rect.is_some_and(small) && hollow(kids, 2) && (web || el.presses())
}
/// Only pictures, or a few more boxes with nothing else in them.
fn hollow(kids: &[Element], deeper: usize) -> bool {
    kids.len() <= 3 && kids.iter().all(|c| match c.string("AXRole").as_deref() {
        Some("AXImage" | "AXUnknown") => true,
        Some("AXGroup") => deeper > 0 && hollow(&c.children(), deeper - 1),
        _ => false,
    })
}

/// The part of the window through which the page that holds this element is seen.
fn seen_through(el: &Element, window: [f64; 4]) -> [f64; 4] {
    let (mut view, mut up) = (window, el.get("AXParent").and_then(Element::from));
    for _ in 0..100 {
        let Some(at) = up else { break };
        match at.string("AXRole").as_deref() {
            Some("AXWebArea") => view = port(at.rect(), window),
            Some("AXWindow") => break,
            _ => {}
        }
        up = at.get("AXParent").and_then(Element::from);
    }
    view
}

/// The boxes out of view that hold something in view: what is under a few points of the page
/// says so. The last one comes first, and `open` gets all that leads there.
fn held_boxes(app: &Element, view: [f64; 4], later: &[Vec<Away>; 2], known: &HashSet<usize>, open: &mut HashSet<usize>) -> Vec<Away> {
    let mut found: Vec<Away> = vec![];
    if later.iter().all(Vec::is_empty) { return found; }
    for (x, y) in spots(view) {
        let (mut at, mut path) = (app.under(x, y), vec![]);
        while let Some(el) = at.take() {
            let me = number(&el);
            if known.contains(&me) || path.len() > 24 { break; }
            path.push(me);
            let away = later.iter().flatten().find(|a| number(&a.el) == me);
            if open.contains(&me) || away.is_some() {
                if !open.contains(&me) { found.extend(away.cloned()); }
                open.extend(path);
                break;
            }
            at = el.get("AXParent").and_then(Element::from);
        }
    }
    found.sort_by_key(|a| a.at);
    found
}

struct Scan {
    nodes: Vec<Node>,
    handles: Vec<(Element, bool)>,
    info: Truncation,
    page: Option<[f64; 4]>,
}

impl Native {
    pub(super) fn read_tree(&mut self) -> Result<Vec<Node>> {
        self.confirm_identity()?;
        // A page may need a moment to build its tree after accessibility is switched on, and older
        // versions of Chromium two seconds. Chrome builds no page tree at all until then, so "no
        // page yet" waits too.
        let wait = self.web_wait.take().map(|t| t + Duration::from_millis(2300));
        let scan = loop {
            let scan = self.scan()?;
            let no_page = scan.info.empty_web || !scan.handles.iter().any(|(_, web)| *web);
            if no_page && wait.is_some_and(|t| Instant::now() < t) {
                thread::sleep(Duration::from_millis(40));
                continue;
            }
            break scan;
        };
        self.active_tab = scan.nodes.iter().zip(&scan.handles)
            .find(|(n, _)| n.toolbar && n.role == "tab" && n.value == "selected")
            .map(|(_, (el, _))| el.clone());
        self.handles = scan.handles;
        self.trunc = scan.info;
        self.page = scan.page;
        Ok(scan.nodes)
    }

    fn scan(&mut self) -> Result<Scan> {
        let app = self.app.as_ref().ok_or("Not attached to an app")?;
        if app.pid() != Some(self.pid) {
            return Err("The app quit".into());
        }
        let window = self.window().ok_or("The app has no open window")?;
        self.window = window.string("AXTitle").unwrap_or_default();
        let keys = CFArray::from_CFTypes(&KEYS.map(CFString::new));
        let wv = window.many(&keys, KEYS.len());
        let wpos: CGPoint = axvalue(&wv[5], kAXValueTypeCGPoint).unwrap_or_default();
        let wsize: CGPoint = axvalue(&wv[6], kAXValueTypeCGSize).unwrap_or_default();
        let bounds = [wpos.x, wpos.y, wpos.x + wsize.x.max(1.), wpos.y + wsize.y.max(1.)];
        let browser = crate::platform::is_browser(&self.name);
        let window_layer = layer_of(&text(&wv[0]).unwrap_or_default(), text(&wv[1]).as_deref());

        // Popped last-in first: dialogs, sheets and menus are read before page content.
        let mut stack: Vec<(Element, Ctx, Within, Option<Raw>)> = vec![];
        let top = Within { number: 0, view: bounds, end: bounds[3] };
        let (mut layered, mut plain) = (vec![], vec![]);
        for c in window.children().into_iter().rev() {
            let layer = layer_of(&c.string("AXRole").unwrap_or_default(), c.string("AXSubrole").as_deref());
            let cx = Ctx { web: false, layer: layer.or(window_layer) };
            if layer.is_some() { layered.push((c, cx, top, None)) } else { plain.push((c, cx, top, None)) }
        }
        stack.extend(plain);
        stack.extend(layered);
        // Open menus live under the app, not the window.
        stack.extend(
            app.children().into_iter().filter(|c| c.string("AXRole").as_deref() == Some("AXMenu")).map(|c| (c, Ctx { web: false, layer: Some("menu") }, top, None)),
        );

        let started = Instant::now();
        let (mut limit, mut visit_cap, mut time) = budget(false);
        let mut items: Vec<(Element, bool, Node)> = vec![];
        // What starts above the window and what starts below it.
        let mut later: [Vec<Away>; 2] = [vec![], vec![]];
        // All that was read, and the boxes to look into although they are away themselves.
        let (mut known, mut open) = (HashSet::new(), HashSet::new());
        let (mut held, mut rest): (Option<Vec<Away>>, _) = (None, vec![]);
        let mut page = None;
        let mut info = Truncation::default();
        let mut largest = 0.;
        let mut visited = 0;
        self.secure = SecureFields::at(self.front_window().map(|w| w.rect));
        loop {
            let Some((el, cx, within, raw)) = stack.pop() else {
                // Bars that stay in view while a page scrolls hang in boxes that went away with it:
                // those are read too, each at its place.
                items.append(&mut rest);
                if held.is_none() { held = Some(page.map_or(vec![], |view| held_boxes(app, view, &later, &known, &mut open))); }
                let Some(away) = held.as_mut().and_then(Vec::pop) else { break };
                rest = items.split_off(away.at);
                stack.push((away.el, away.cx, away.within, None));
                continue;
            };
            visited += 1;
            if visited > visit_cap || started.elapsed() > time {
                items.append(&mut rest);
                info.truncated = true;
                break;
            }
            let Some(mut raw) = raw.or_else(|| Raw::parse(&el.many(&keys, KEYS.len()))) else { continue };
            if raw.secure {
                self.secure.record(raw.rect);
                continue;
            }
            // Firefox says at once that it is loading the next page. The others keep calling the
            // old page complete until the new one is there.
            if raw.role == "AXWebArea" && !cx.web && is_firefox(&self.name) {
                info.loading = el.get("AXLoadingProgress").and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_f64()).map(|part| part < 1.);
            }
            let web = cx.web || raw.role == "AXWebArea";
            if browser && !web && notice_bar(&raw.role, raw.rect, Some([bounds[0], bounds[1], bounds[2] - bounds[0], bounds[3] - bounds[1]])) { raw.layer = None; }
            let layer = cx.layer.or(raw.layer);
            let mut view = within.view;
            if raw.role == "AXWebArea" {
                (limit, visit_cap, time) = budget(true);
                if !cx.web { view = port(raw.rect, view); }
            }
            let cx = Ctx { web, layer };
            let place = raw.rect.map_or(Side::In, |r| side(r, view));
            // The day, month and year of a date in a page are fields of their own.
            let leaf = raw.leaf() && !(web && raw.kind == "datefield");
            // Some browsers report what is scrolled out of view as a line along the page's edge.
            let place = if web && leaf && !raw.focused && raw.rect.is_some_and(squashed) && !raw.rect.is_some_and(|r| joined(r, if raw.name.is_empty() { &raw.value } else { &raw.name }, view)) { Side::Above } else { place };
            // Its own place says nothing about what is in it.
            let bare = web && !leaf && raw.rect.is_some_and(no_height);
            // Down to where the next thing begins, or to the end of what holds both.
            let end = if !web || leaf { within.end } else {
                let next = stack.last_mut().filter(|(_, _, w, _)| w.number == within.number).and_then(|(el, _, _, known)| {
                    if known.is_none() { *known = Raw::parse(&el.many(&keys, KEYS.len())); }
                    known.as_ref()?.rect.filter(|r| r[2] > 4. && r[3] > 1.)
                });
                let next = next.map_or(within.end, |r| r[1]);
                raw.rect.map_or(next, |r| next.max(r[1] + r[3]))
            };
            let me = number(&el);
            let over = web && !leaf && (matches!(place, Side::Above) && crate::platform::runs_over(end, view[1]) || open.contains(&me));
            if !matches!(place, Side::In) && !bare && !over {
                // Off-screen: only counted, never listed.
                match place {
                    Side::Above | Side::Below if leaf && raw.actionable() && raw.enabled => {
                        if matches!(place, Side::Above) { info.above += 1 } else { info.below += 1 }
                    }
                    Side::Above if !leaf => later[0].push(Away { el, cx, within: Within { view, ..within }, at: items.len() }),
                    Side::Below if !leaf => later[1].push(Away { el, cx, within: Within { view, ..within }, at: items.len() }),
                    _ => {}
                }
                continue;
            }
            known.insert(me);
            if !leaf {
                let kids = el.children();
                // The largest page is the one that counts: some apps keep a small empty one for good.
                let size = raw.rect.map_or(0., |r| r[2] * r[3]);
                if raw.role == "AXWebArea" && size >= largest {
                    (largest, info.empty_web, page) = (size, kids.is_empty(), Some(view));
                }
                if !bare && matches!(place, Side::In) && icon(&el, &raw, web, &kids) {
                    raw.kind = "button";
                } else {
                    let within = Within { number: visited, view, end };
                    stack.extend(kids.into_iter().rev().map(|c| (c, cx, within, None)));
                }
            }
            if bare || raw.kind.is_empty() || !matches!(place, Side::In) || (matches!(raw.kind, "text" | "image") && raw.name.is_empty()) || raw.window_frame {
                continue;
            }
            let n = node_of(&el, &raw, web, layer);
            items.push((el, web, n));
        }
        // Is there more that way? A short look tells. To count all of a long page took five times as
        // long as reading the part in view, every time anything was read.
        for (i, branches) in later.into_iter().enumerate() {
            let mut branches: Vec<(Element, [f64; 4])> = branches.into_iter().map(|a| (a.el, a.within.view)).collect();
            let found = if i == 0 { &mut info.above } else { &mut info.below };
            for look in 0.. {
                let Some((el, view)) = branches.pop() else { break };
                if look == 150 || *found >= MANY || started.elapsed() > time {
                    *found = (*found).max(1);
                    break;
                }
                let Some(raw) = Raw::parse(&el.many(&keys, KEYS.len())) else { continue };
                if raw.secure {
                    continue;
                }
                if raw.leaf() {
                    let there = raw.rect.map(|r| side(r, view));
                    *found += usize::from(raw.actionable() && raw.enabled && matches!((i, there), (0, Some(Side::Above)) | (1, Some(Side::Below))));
                } else {
                    branches.extend(el.children().into_iter().map(|c| (c, view)));
                }
            }
        }

        // Outside any web page: in a browser these are the browser's own bars (see Session::filtered).
        for (_, web, n) in items.iter_mut() {
            n.toolbar = own_bar(browser, *web);
        }
        let ranks: Vec<Rank> = items.iter().enumerate().map(|(i, (_, _, n))| Rank {
            layer: n.layer.is_some(), actionable: n.click || n.edit, enabled: n.enabled,
            holder: items.get(i + 1).is_some_and(|(_, _, next)| n.only_holds(next)),
        }).collect();
        let keep = select(&ranks, limit);
        if keep.len() < items.len() {
            info.truncated = true;
        }
        let mut slots: Vec<Option<(Element, bool, Node)>> = items.into_iter().map(Some).collect();
        let (mut nodes, mut handles) = (vec![], vec![]);
        let named = Instant::now();
        let mut lookups = 0;
        for i in keep {
            let Some((el, web, mut n)) = slots[i].take() else { continue };
            if n.name.is_empty() && (wants_child_name(&n.role) || n.selected && matches!(n.role.as_str(), "row" | "cell")) && lookups < 40 && named.elapsed() < Duration::from_millis(300) {
                lookups += 1;
                if let Some(s) = descendant_label(&el, 3) {
                    n.name = crate::engine::session::shorten(&s, crate::engine::session::NAME);
                }
            }
            nodes.push(n);
            handles.push((el, web));
        }
        Ok(Scan { nodes, handles, info, page })
    }
}

impl Native {
    /// Go through the whole window in the order of the page, off-screen content included, until
    /// `each` has seen enough. It is told in which boxes each thing is, the outermost first. True
    /// when that was all of it.
    fn walk(&self, time: Duration, each: &mut dyn FnMut(&Element, Node, &[usize]) -> bool) -> Result<bool> {
        let app = self.app.as_ref().ok_or("Not attached to an app")?;
        let window = self.window().ok_or("The app has no open window")?;
        let keys = CFArray::from_CFTypes(&KEYS.map(CFString::new));
        let mut stack: Vec<(Element, Ctx, usize)> = window.children().into_iter().rev().map(|c| (c, Ctx { web: false, layer: None }, 0)).collect();
        stack.extend(app.children().into_iter().filter(|c| c.string("AXRole").as_deref() == Some("AXMenu")).map(|c| (c, Ctx { web: false, layer: Some("menu") }, 0)));
        let browser = crate::platform::is_browser(&self.name);
        let frame = window.rect();
        let started = Instant::now();
        let (mut visited, mut lookups, mut boxes) = (0, 0, vec![]);
        while let Some((el, cx, depth)) = stack.pop() {
            visited += 1;
            boxes.truncate(depth);
            if visited > 20_000 || started.elapsed() > time { return Ok(false); }
            let Some(mut raw) = Raw::parse(&el.many(&keys, KEYS.len())) else { continue };
            if raw.secure {
                continue;
            }
            if browser && !cx.web && notice_bar(&raw.role, raw.rect, frame) { raw.layer = None; }
            let cx = Ctx { web: cx.web || raw.role == "AXWebArea", layer: cx.layer.or(raw.layer) };
            if !raw.leaf() || cx.web && raw.kind == "datefield" {
                let kids = el.children();
                if icon(&el, &raw, cx.web, &kids) {
                    raw.kind = "button";
                } else {
                    boxes.push(visited);
                    stack.extend(kids.into_iter().rev().map(|c| (c, cx, boxes.len())));
                }
            }
            if raw.kind.is_empty() {
                continue;
            }
            let mut n = node_of(&el, &raw, cx.web, cx.layer);
            n.toolbar = own_bar(browser, cx.web);
            if n.name.is_empty() && wants_child_name(&n.role) && lookups < 60 {
                lookups += 1;
                if let Some(s) = descendant_label(&el, 3) { n.name = crate::engine::session::shorten(&s, crate::engine::session::NAME); }
            }
            if !each(&el, n, &boxes) { return Ok(false); }
        }
        Ok(true)
    }

    /// Search the whole window.
    pub(super) fn search(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> {
        self.confirm_identity()?;
        let mut hits = vec![];
        let all = self.walk(Duration::from_secs(3), &mut |_, n, _| {
            if want(&n) {
                if hits.len() == most { return false; }
                hits.push(n);
            }
            true
        })?;
        Ok((hits, all))
    }

    /// All of the page, each thing with the boxes it is in. None when that was not all.
    pub(super) fn boxed(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> {
        self.confirm_identity()?;
        let mut page = vec![];
        let all = self.walk(Duration::from_secs(3), &mut |_, n, boxes| {
            if !n.toolbar { page.push((n, boxes.to_vec())); }
            page.len() < 9000
        })?;
        Ok(all.then_some(page))
    }

    /// Scroll the match with this number into view. Sites keep links far beside the page that only
    /// screen readers find: those come last, and one without any size does not count.
    pub(super) fn show(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> {
        self.confirm_identity()?;
        let Some([x, y, w, h]) = self.window().and_then(|w| w.rect()) else { return Ok(None) };
        let aside = |r: &[f64; 4]| r[0] + r[2] <= x || r[0] >= x + w;
        let (mut here, mut beside) = (vec![], vec![]);
        self.walk(Duration::from_millis(1500), &mut |el, n, _| {
            if let Some(r) = n.rect.filter(|r| (r[2] > 4. || r[3] > 4.) && want(&n)) {
                if aside(&r) { beside.push(el.clone()) } else { here.push(el.clone()) }
            }
            here.len() <= nth
        })?;
        let Some(el) = here.iter().chain(&beside).nth(nth) else { return Ok(None) };
        let begun = Instant::now();
        let told = |shown: bool, what: &str| { crate::agent::trace(begun, what); Ok(Some(shown)) };
        let scrolled = {
            let _turn = self.guard(input::Input::Target)?;
            el.act("AXScrollToVisible") == 0
        };
        if !scrolled { return told(false, "the app does not scroll there"); }
        // In view and standing still: pages scroll with an animation.
        let (mut last, view) = (None, seen_through(el, [x, y, x + w, y + h]));
        for _ in 0..10 {
            let now = el.rect().filter(|r| r[2] > 4. && r[3] > 4. && shown(*r, view));
            if now.is_some() && now == last { return told(true, "scrolled into view"); }
            last = now;
            thread::sleep(Duration::from_millis(40));
        }
        told(false, "it stays out of view")
    }
}
