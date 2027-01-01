use super::*;
use crate::platform::{exactly, is_browser, Pick};

pub(super) fn api() -> Result<UIAutomation> {
    UIAutomation::new().map_err(|_| "UI Automation is unavailable".to_string())
}
pub(super) fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// A top-level window, the program file it belongs to (without ".exe") and what people call that app.
pub(super) struct Win {
    pub(super) hwnd: isize,
    pub(super) pid: u32,
    pub(super) title: String,
    pub(super) exe: String,
    pub(super) name: String,
}

pub(super) fn ordinary(w: &Win) -> bool { belongs_to(w.hwnd) == 0 && class(w.hwnd) != "#32770" }

/// Top-level windows in z-order, front first, without the taskbar, which lies over all of them. Minimized ones only when they are asked for: there is
/// nothing to read in them.
///
/// Windows is asked and not the apps: one that is just starting answers only when it is done with that.
/// What a list that opens shows while it is closed. Those of newer apps have no value to read, only what is chosen in them.
fn chosen(el: &UIElement) -> Option<String> {
    let name = el.get_pattern::<UISelectionPattern>().ok()?.get_selection().ok()?.first()?.get_name().ok()?;
    Some(crate::engine::session::clip(&name, 200))
}

pub(super) fn windows(minimized: bool) -> Vec<Win> {
    unsafe extern "system" fn collect(hwnd: isize, data: isize) -> i32 {
        unsafe { (*(data as *mut Vec<isize>)).push(hwnd) };
        1
    }
    let mut all: Vec<isize> = vec![];
    unsafe { EnumWindows(collect, &mut all as *mut _ as isize) };
    let me = std::process::id();
    let seen = |hwnd: isize| unsafe { IsWindowVisible(hwnd) } != 0;
    let mut out: Vec<Win> = vec![];
    for hwnd in all {
        // A dialog comes with the window it belongs to.
        if !seen(hwnd) || belongs_to(hwnd) != 0 && seen(belongs_to(hwnd)) { continue; }
        let (pid, title) = (owner(hwnd), clean(&window_title(hwnd)));
        if pid == 0 || pid == me || title.is_empty() || matches!(class(hwnd).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") { continue; }
        let small = unsafe { IsIconic(hwnd) } != 0;
        if small && !minimized || arrange::is_cloaked(hwnd) || !small && frame_of(hwnd).is_none_or(|[_, _, w, h]| w < 1. || h < 1.) { continue; }
        let exe = out.iter().find(|o| o.pid == pid).map(|o| o.exe.clone())
            .or_else(|| Some(process(pid).ok()?.1.file_stem()?.to_string_lossy().into_owned())).unwrap_or_default();
        // Its settings and its questions are for the person alone. A page about it in a browser is something else.
        if exe.to_lowercase().starts_with("openfall") || exe.is_empty() && title.starts_with("Openfall") { continue; }
        let name = app_name(&exe, &title);
        out.push(Win { hwnd, pid, title, exe, name });
        if out.len() > 64 {
            break;
        }
    }
    out
}

pub(super) fn find(name: &str, minimized: bool) -> Option<Win> {
    let want = name.trim().to_lowercase();
    if want.is_empty() { return None; }
    let mut all = windows(minimized);
    // The desktop belongs to the Explorer, but is no window of it.
    all.retain(|w| class(w.hwnd) != "Progman");
    let called = |n: &str| all.iter().position(|w| w.name.to_lowercase() == n);
    let names: Vec<String> = all.iter().map(|w| w.name.clone()).collect();
    let pos = all
        .iter()
        .position(|w| w.exe.to_lowercase() == want.trim_end_matches(".exe"))
        .or_else(|| called(&want))
        .or_else(|| match exactly(&want, &names) { Pick::One(n) => called(&n.to_lowercase()), _ => None })
        .or_else(|| all.iter().position(|w| titled(&w.title, &want)))
        // The title of a browser is that of a page, and pages are about anything.
        .or_else(|| all.iter().position(|w| !is_browser(&w.name) && w.title.to_lowercase().contains(&want)))?;
    all.into_iter().nth(pos)
}

pub(super) fn simple_role(t: ControlType) -> &'static str {
    match t {
        ControlType::Button | ControlType::SplitButton => "button",
        ControlType::Hyperlink => "link",
        ControlType::Edit => "textfield",
        ControlType::Document => "document",
        ControlType::ComboBox => "combobox",
        ControlType::Text => "text",
        ControlType::CheckBox => "checkbox",
        ControlType::RadioButton => "radio",
        ControlType::TabItem => "tab",
        ControlType::MenuItem => "menuitem",
        ControlType::ListItem => "row",
        ControlType::TreeItem => "treeitem",
        ControlType::DataItem => "cell",
        ControlType::Slider => "slider",
        ControlType::Spinner => "stepper",
        ControlType::Image => "image",
        ControlType::Header | ControlType::HeaderItem => "heading",
        _ => "",
    }
}
/// Something a person clicks or fills in.
fn control(t: ControlType) -> bool {
    matches!(t, ControlType::Button | ControlType::SplitButton | ControlType::Hyperlink | ControlType::Edit | ControlType::ComboBox
        | ControlType::CheckBox | ControlType::RadioButton | ControlType::TabItem | ControlType::MenuItem | ControlType::Slider | ControlType::Spinner)
}
/// The same with the rows of a list or a tree. On a page those are any items of any list.
fn counts(t: ControlType, web: bool) -> bool { control(t) || !web && matches!(t, ControlType::ListItem | ControlType::TreeItem) }
/// What is in one of these is what its name says already. In a menu, a list or a tree it is more.
fn whole(t: ControlType) -> bool {
    matches!(t, ControlType::Button | ControlType::Hyperlink | ControlType::Edit | ControlType::CheckBox | ControlType::RadioButton
        | ControlType::TabItem | ControlType::Slider | ControlType::Text | ControlType::Image)
}

/// All that is asked about every element. Each question alone is a call into the other app, and a
/// page has thousands of elements: this way one call brings the element and all the answers.
fn questions(ui: &UIAutomation) -> Result<UICacheRequest> {
    let all = ui.create_cache_request().map_err(err)?;
    for p in [UIProperty::ControlType, UIProperty::Name, UIProperty::BoundingRectangle, UIProperty::IsOffscreen, UIProperty::IsPassword,
        UIProperty::IsEnabled, UIProperty::HasKeyboardFocus, UIProperty::NativeWindowHandle, UIProperty::FrameworkId, UIProperty::AriaRole,
        UIProperty::AriaProperties, UIProperty::IsInvokePatternAvailable, UIProperty::IsSelectionItemPatternAvailable] {
        all.add_property(p).map_err(err)?;
    }
    // Windows knows this one since late 2018. Without it dialogs are told by their window.
    let _ = all.add_property(UIProperty::IsDialog);
    Ok(all)
}
fn words(el: &UIElement, p: UIProperty) -> String { el.get_cached_property_value(p).and_then(|v| v.get_string()).unwrap_or_default() }
fn yes(el: &UIElement, p: UIProperty) -> bool { el.get_cached_property_value(p).ok().and_then(|v| v.try_into().ok()).unwrap_or(false) }

/// What hangs out of a box may be in full view while the box itself is away: then how far down that
/// may go, as far as it is known. `end` is where what holds the box ends, `top` where the view begins.
fn hangs_to(walker: &UITreeWalker, el: &UIElement, next: Option<&UIElement>, end: Option<f64>, top: f64) -> Option<Option<f64>> {
    if !matches!(el.get_cached_control_type(), Ok(ControlType::List | ControlType::ListItem | ControlType::Group | ControlType::Pane | ControlType::Custom)) { return None; }
    let r = el.get_cached_bounding_rectangle().ok()?;
    if r.get_bottom() - r.get_top() < 1 { return (r.get_right() - r.get_left() > 4).then_some(end); }
    // Below the view, and not above it or behind the browser's bars.
    if f64::from(r.get_bottom()) > top + 200. { return None; }
    let next = next.and_then(bounds).map(|r| r[1]).or(end)
        .or_else(|| walker.get_parent(el).ok().and_then(|p| p.get_bounding_rectangle().ok()).map(|r| f64::from(r.get_bottom())))?;
    crate::platform::runs_over(next, top).then_some(Some(next))
}
fn bounds(el: &UIElement) -> Option<Area> {
    let r = el.get_cached_bounding_rectangle().ok()?;
    let (x, y) = (r.get_left() as f64, r.get_top() as f64);
    let (w, h) = (r.get_right() as f64 - x, r.get_bottom() as f64 - y);
    (w > 0. && h > 0.).then_some([x, y, w, h])
}

#[link(name = "oleaut32")]
extern "system" {
    fn SafeArrayGetUBound(a: *mut std::ffi::c_void, dim: u32, last: *mut i32) -> i32;
    fn SafeArrayAccessData(a: *mut std::ffi::c_void, data: *mut *mut i32) -> i32;
    fn SafeArrayUnaccessData(a: *mut std::ffi::c_void) -> i32;
    fn SafeArrayDestroy(a: *mut std::ffi::c_void) -> i32;
}
/// Tells an element from all others. The array it comes in is ours to give back: the function of
/// the crate keeps it for good, and every read asks for hundreds.
pub(super) fn key(el: &UIElement) -> Option<String> {
    let (mut last, mut data) = (-1, std::ptr::null_mut::<i32>());
    unsafe {
        let a: *mut std::ffi::c_void = el.as_ref().GetRuntimeId().ok()?.cast();
        if a.is_null() { return None; }
        let id = (SafeArrayGetUBound(a, 1, &mut last) >= 0 && last >= 0 && SafeArrayAccessData(a, &mut data) >= 0).then(|| {
            let id = std::slice::from_raw_parts(data, last as usize + 1).iter().map(|n| n.to_string()).collect::<Vec<_>>().join(".");
            SafeArrayUnaccessData(a);
            id
        });
        SafeArrayDestroy(a);
        id
    }
}

/// What is known about the place of an element.
#[derive(Clone)]
struct Within {
    /// In a web page, and not in the browser's own bars.
    web: bool,
    layer: Option<&'static str>,
    /// What the row or control around it is called.
    said: Option<Rc<str>>,
    view: Area,
    end: Option<f64>,
}
/// Something to read, whether it stands `alone` or with what comes after it, and where it is.
struct Branch {
    el: UIElement,
    alone: bool,
    within: Within,
}

impl Native {
    pub(super) fn ui(&self) -> Result<&UIAutomation> {
        self.api.as_ref().ok_or_else(|| "Attach first".to_string())
    }
    pub(super) fn root(&self) -> Result<UIElement> {
        if self.hwnd == 0 || unsafe { IsWindow(self.hwnd) } == 0 {
            return Err("The window closed. Observe again.".into());
        }
        self.ui()?.element_from_handle(self.hwnd.into()).map_err(err)
    }
    pub(super) fn take(&mut self, ui: UIAutomation, w: Win) {
        self.gecko = class(w.hwnd) == "MozillaWindowClass";
        self.menus = Default::default();
        (self.hwnd, self.main, self.pid) = (w.hwnd, w.hwnd, w.pid);
        (self.name, self.title) = (w.name, w.title);
        self.shared = w.exe.eq_ignore_ascii_case("applicationframehost");
        // Browsers, and apps that are made like one.
        let class = class(w.hwnd);
        self.wait = (class.starts_with("Chrome_WidgetWin") || class == "MozillaWindowClass").then(Instant::now);
        self.secure = SecureFields::default();
        self.handles.clear();
        self.doc.borrow_mut().take();
        self.api = Some(ui);
        self.follow();
    }
    /// Keyboard input lands in the foreground window only.
    pub(super) fn front(&self) -> Result<()> {
        let fg = unsafe { GetForegroundWindow() };
        if fg == self.hwnd {
            return Ok(());
        }
        bring(self.hwnd);
        std::thread::sleep(Duration::from_millis(60));
        if unsafe { GetForegroundWindow() } == self.hwnd {
            self.confirm_identity()
        } else {
            Err(format!("Windows would not bring {} to the front for typing. Click it once, then ask again.", self.title))
        }
    }
    /// Menus and dialogs that are open over the window are windows of their own.
    fn over(&self) -> Vec<isize> {
        let (mut out, mut w) = (vec![], 0);
        // The list may change meanwhile: never go on for ever.
        for _ in 0..4000 {
            w = unsafe { FindWindowExW(0, w, std::ptr::null(), std::ptr::null()) };
            if w == 0 || out.len() == 8 { break; }
            if w != self.hwnd && unsafe { IsWindowVisible(w) } != 0 && owner(w) == self.pid
                && (belongs_to(w) == self.hwnd || class(w) == "#32768")
                && frame_of(w).is_some_and(|r| r[2] > 8. && r[3] > 8.) { out.push(w); }
        }
        out
    }
    pub(super) fn walk(&mut self) -> Result<Vec<Node>> {
        let ui = self.ui()?.clone();
        let walker = ui.get_control_view_walker().map_err(err)?;
        let ask = questions(&ui)?;
        let start = Instant::now();
        let window = self.geometry().ok_or("The window closed. Observe again.")?;
        let browser = is_browser(&self.name);
        self.secure = SecureFields::at(Some(window));
        self.handles.clear();
        self.page = None;
        self.left_out = Truncation::default();
        let first = |el: &UIElement| walker.get_first_child_build_cache(el, &ask).ok();

        // Popped last-in first: menus and dialogs are read before the window under them.
        let mut stack = vec![];
        let over = self.over();
        for hwnd in std::iter::once(self.hwnd).chain(over.iter().copied()) {
            let Ok(el) = ui.element_from_handle_build_cache(hwnd.into(), &ask) else { continue };
            let kind = el.get_cached_control_type().unwrap_or(ControlType::Pane);
            if hwnd != self.hwnd && kind == ControlType::ToolTip { continue; }
            let dialog = kind == ControlType::Window && belongs_to(hwnd) != 0 || el.is_cached_dialog().unwrap_or(false);
            let layer = if dialog { Some("dialog") } else { (hwnd != self.hwnd).then_some("menu") };
            let view = frame_of(hwnd).unwrap_or(window);
            if let Some(el) = first(&el) { stack.push(Branch { el, alone: false, within: Within { web: false, layer, said: None, view, end: None } }); }
        }

        let mut nodes = vec![];
        let mut later: [Vec<Branch>; 2] = [vec![], vec![]];
        let (mut limit, mut visits, mut time) = budget(false);
        let (mut visited, mut largest, mut page) = (0, 0., None);
        while let Some(Branch { el, alone, within }) = stack.pop() {
            visited += 1;
            if visited > visits || nodes.len() >= limit || start.elapsed() > time {
                self.left_out.truncated = true;
                break;
            }
            let next = if alone { None } else { walker.get_next_sibling_build_cache(&el, &ask).ok() };
            if let Some(peer) = &next {
                stack.push(Branch { el: peer.clone(), alone: false, within: within.clone() })
            }
            let Ok(kind) = el.get_cached_control_type() else { continue };
            if kind == ControlType::MenuBar && !within.web {
                let (hwnd,pid) = (self.hwnd,self.pid);
                self.menus.begin(move || {
                    if owner(hwnd) != pid { return None; }
                    let desk = Native { hwnd, pid, api: Some(api().ok()?), ..Default::default() };
                    Some(desk.menu_items()?.into_iter().map(|(c,_)| c).collect())
                });
            }
            let hwnd: isize = el.get_cached_native_window_handle().map(|h| h.into()).unwrap_or(0);
            // Read already, as a window of its own.
            if hwnd != 0 && over.contains(&hwnd) { continue; }
            let rect = bounds(&el);
            let enabled = el.is_cached_enabled().unwrap_or(true);
            if el.is_cached_offscreen().unwrap_or(false) {
                let way = rect.and_then(|r| way(r, within.view));
                if counts(kind, within.web) {
                    if let Some(i) = way.filter(|_| enabled) { *(if i == 0 { &mut self.left_out.above } else { &mut self.left_out.below }) += 1; }
                } else if let Some(end) = hangs_to(&walker, &el, next.as_ref(), within.end, within.view[1]) {
                    if let Some(el) = first(&el) { stack.push(Branch { el, alone: false, within: Within { end, ..within } }) }
                } else if let Some(i) = way.filter(|_| !whole(kind)) {
                    later[i].push(Branch { el, alone: true, within });
                }
                continue;
            }
            if el.is_cached_password().unwrap_or(false) {
                self.secure.record(rect);
                continue;
            }
            let layer = within.layer.or(match kind {
                ControlType::Menu => Some("menu"),
                // One with a window of its own that is no popup is a document in its app's window.
                ControlType::Window if hwnd == 0 => Some("dialog"),
                _ => el.is_cached_dialog().unwrap_or(false).then_some("dialog"),
            });
            // The page itself, or a page in the page.
            if kind == ControlType::Document && (within.web || browser || matches!(words(&el, UIProperty::FrameworkId).as_str(), "Chrome" | "Gecko")) {
                (limit, visits, time) = budget(true);
                let view = if within.web { within.view } else { port(rect, window) };
                let child = first(&el);
                // The largest page is the one that counts: some apps keep a small empty one for good.
                let size = rect.map_or(0., |r| r[2] * r[3]);
                if !within.web && size >= largest {
                    (largest, page) = (size, Some(child.is_none()));
                    self.page = rect.map(|_| view);
                }
                if let Some(el) = child { stack.push(Branch { el, alone: false, within: Within { web: true, layer, said: None, view, end: None } }) }
                continue;
            }
            let name = el.get_cached_name().unwrap_or_default();
            let named = !name.trim().is_empty();
            let mut role = simple_role(kind);
            match (kind, words(&el, UIProperty::AriaRole).as_str()) {
                (ControlType::Text, "heading") => role = "heading",
                (ControlType::Edit, "searchbox") => role = "searchfield",
                (ControlType::Edit, _) if many_lines(&words(&el, UIProperty::AriaProperties)) => role = "textarea",
                _ => {}
            }
            // On a page every item of a list is one of these, whether it can be clicked or not.
            let plain = within.web && kind == ControlType::ListItem && !yes(&el, UIProperty::IsInvokePatternAvailable) && !yes(&el, UIProperty::IsSelectionItemPatternAvailable);
            if plain { role = ""; }
            if role == "text" && repeats(within.said.as_deref(), &name) { continue; }
            // What is in a field is its value, whether the field has a name or not.
            if !whole(kind) || !named && kind != ControlType::Edit || role == "heading" {
                if let Some(el) = first(&el) {
                    let said = if named && matches!(role, "row" | "cell" | "treeitem" | "heading") { Some(name.as_str().into()) } else { within.said.clone() };
                    stack.push(Branch { el, alone: false, within: Within { layer, said, end: None, ..within } })
                }
            }
            if plain { continue; }
            let mut node = Node::new(String::new(), role, &name, "");
            if matches!(kind, ControlType::Edit | ControlType::ComboBox | ControlType::Document | ControlType::Spinner) {
                if let Ok(p) = el.get_pattern::<UIValuePattern>() {
                    node.value = crate::engine::session::clip(&p.get_value().unwrap_or_default(), 2000);
                    node.edit = p.is_readonly().ok() == Some(false);
                } else if kind == ControlType::ComboBox { node.value = chosen(&el).unwrap_or_default(); }
            }
            if kind == ControlType::Slider {
                if let Ok(v) = el.get_pattern::<UIRangeValuePattern>().and_then(|p| p.get_value()) { node.value = v.to_string(); }
            }
            let toggled = || el.get_pattern::<UITogglePattern>().and_then(|p| p.get_toggle_state()).ok().map(|s| match s { ToggleState::On => "1", ToggleState::Off => "0", _ => "2" });
            let selection = if matches!(kind, ControlType::RadioButton | ControlType::TabItem)
                || layer == Some("dialog") && yes(&el, UIProperty::IsSelectionItemPatternAvailable) {
                el.get_pattern::<UISelectionItemPattern>().and_then(|p| p.is_selected()).ok()
            } else { None };
            node.selected = selection == Some(true);
            let held = match kind {
                ControlType::CheckBox => toggled(),
                // The switches of the system's settings are buttons that say how they stand.
                ControlType::Button if !browser => toggled().inspect(|_| node.role = "switch".into()),
                ControlType::RadioButton | ControlType::TabItem => selection.map(|on| if on { "1" } else { "0" }),
                _ => None,
            };
            if let Some(held) = held.and_then(|v| crate::platform::held(&node.role, v)) { node.value = held.into(); }
            node.click = matches!(kind, ControlType::Button | ControlType::SplitButton | ControlType::Hyperlink | ControlType::MenuItem
                | ControlType::CheckBox | ControlType::RadioButton | ControlType::TabItem | ControlType::ListItem | ControlType::TreeItem);
            if !named && node.value.is_empty() && !node.click && !node.edit {
                continue;
            }
            if role.is_empty() && !node.click && !node.edit {
                // Unnamed containers and panes are noise; named ones are context.
                if !matches!(kind, ControlType::Group | ControlType::Pane | ControlType::Window | ControlType::StatusBar) {
                    continue;
                }
                node.role = "group".into();
            }
            node.focused = el.has_cached_keyboard_focus().unwrap_or(false);
            node.enabled = enabled;
            node.layer = layer;
            node.toolbar = browser && !within.web;
            node.rect = rect;
            node.key = key(&el).unwrap_or_else(|| format!("{role}:{name}"));
            nodes.push(node);
            self.handles.push(el);
        }
        self.left_out.empty_web = page == Some(true);
        self.no_page = page != Some(false);
        for (i, boxes) in later.into_iter().enumerate() {
            let found = if i == 0 { &mut self.left_out.above } else { &mut self.left_out.below };
            look(boxes, found, |Branch { el, alone, within }, more| {
                if !alone { more.extend(walker.get_next_sibling_build_cache(&el, &ask).ok().map(|el| Branch { el, alone, within: within.clone() })); }
                let Ok(kind) = el.get_cached_control_type() else { return 0 };
                if counts(kind, within.web) {
                    return usize::from(el.is_cached_enabled().unwrap_or(true) && bounds(&el).and_then(|r| way(r, within.view)) == Some(i));
                }
                if !whole(kind) { more.extend(first(&el).map(|el| Branch { el, alone: false, within })); }
                0
            }, || start.elapsed() > time);
        }
        Ok(nodes)
    }
    pub(super) fn element(&self, i: Option<usize>) -> Result<&UIElement> {
        let i = i.ok_or("This action needs a target")?;
        self.handles.get(i).ok_or_else(|| "That element is gone. Observe again.".to_string())
    }

    /// Walk the whole window in page order, off-screen content included, reporting each node with
    /// its container path (`boxes`, outermost first). Never reads password fields.
    fn walk_all(&self, time: Duration, each: &mut dyn FnMut(&UIElement, Node, &[usize]) -> bool) -> Result<bool> {
        let ui = self.ui()?.clone();
        let walker = ui.get_control_view_walker().map_err(err)?;
        let ask = questions(&ui)?;
        let start = Instant::now();
        let window = self.geometry().ok_or("The window closed. Observe again.")?;
        let browser = is_browser(&self.name);
        let first = |el: &UIElement| walker.get_first_child_build_cache(el, &ask).ok();

        struct Full { el: UIElement, within: Within, depth: usize }
        let mut stack = vec![];
        let over = self.over();
        for hwnd in std::iter::once(self.hwnd).chain(over.iter().copied()) {
            let Ok(el) = ui.element_from_handle_build_cache(hwnd.into(), &ask) else { continue };
            let kind = el.get_cached_control_type().unwrap_or(ControlType::Pane);
            if hwnd != self.hwnd && kind == ControlType::ToolTip { continue; }
            let dialog = kind == ControlType::Window && belongs_to(hwnd) != 0 || el.is_cached_dialog().unwrap_or(false);
            let layer = if dialog { Some("dialog") } else { (hwnd != self.hwnd).then_some("menu") };
            let view = frame_of(hwnd).unwrap_or(window);
            if let Some(el) = first(&el) {
                stack.push(Full { el, within: Within { web: false, layer, said: None, view, end: None }, depth: 0 });
            }
        }
        let (mut visited, mut boxes) = (0usize, vec![]);
        while let Some(Full { el, within, depth }) = stack.pop() {
            visited += 1;
            boxes.truncate(depth);
            if visited > 20_000 || start.elapsed() > time { return Ok(false); }
            if let Ok(peer) = walker.get_next_sibling_build_cache(&el, &ask) {
                stack.push(Full { el: peer, within: within.clone(), depth });
            }
            let Ok(kind) = el.get_cached_control_type() else { continue };
            let hwnd: isize = el.get_cached_native_window_handle().map(|h| h.into()).unwrap_or(0);
            if hwnd != 0 && over.contains(&hwnd) { continue; }
            if is_password_or_unknown(el.is_cached_password()) { continue; }
            let rect = bounds(&el);
            let enabled = el.is_cached_enabled().unwrap_or(true);
            let layer = within.layer.or(match kind {
                ControlType::Menu => Some("menu"),
                ControlType::Window if hwnd == 0 => Some("dialog"),
                _ => el.is_cached_dialog().unwrap_or(false).then_some("dialog"),
            });
            if kind == ControlType::Document && (within.web || browser || matches!(words(&el, UIProperty::FrameworkId).as_str(), "Chrome" | "Gecko")) {
                let view = if within.web { within.view } else { port(rect, window) };
                if let Some(child) = first(&el) {
                    boxes.push(visited);
                    stack.push(Full { el: child, within: Within { web: true, layer, said: None, view, end: None }, depth: boxes.len() });
                }
                continue;
            }
            let name = el.get_cached_name().unwrap_or_default();
            let named = !name.trim().is_empty();
            let mut role = simple_role(kind);
            match (kind, words(&el, UIProperty::AriaRole).as_str()) {
                (ControlType::Text, "heading") => role = "heading",
                (ControlType::Edit, "searchbox") => role = "searchfield",
                (ControlType::Edit, _) if many_lines(&words(&el, UIProperty::AriaProperties)) => role = "textarea",
                _ => {}
            }
            let plain = within.web && kind == ControlType::ListItem && !yes(&el, UIProperty::IsInvokePatternAvailable) && !yes(&el, UIProperty::IsSelectionItemPatternAvailable);
            if plain { role = ""; }
            if role == "text" && repeats(within.said.as_deref(), &name) { continue; }
            if !whole(kind) || !named && kind != ControlType::Edit || role == "heading" {
                if let Some(child) = first(&el) {
                    let said = if named && matches!(role, "row" | "cell" | "treeitem" | "heading") { Some(name.as_str().into()) } else { within.said.clone() };
                    boxes.push(visited);
                    stack.push(Full { el: child, within: Within { layer, said, end: None, ..within }, depth: boxes.len() });
                }
            }
            if plain { continue; }
            let mut node = Node::new(String::new(), role, &name, "");
            if matches!(kind, ControlType::Edit | ControlType::ComboBox | ControlType::Document | ControlType::Spinner) {
                if let Ok(p) = el.get_pattern::<UIValuePattern>() {
                    node.value = crate::engine::session::clip(&p.get_value().unwrap_or_default(), 2000);
                    node.edit = p.is_readonly().ok() == Some(false);
                } else if kind == ControlType::ComboBox { node.value = chosen(&el).unwrap_or_default(); }
            }
            if kind == ControlType::Slider {
                if let Ok(v) = el.get_pattern::<UIRangeValuePattern>().and_then(|p| p.get_value()) { node.value = v.to_string(); }
            }
            let toggled = || el.get_pattern::<UITogglePattern>().and_then(|p| p.get_toggle_state()).ok().map(|s| match s { ToggleState::On => "1", ToggleState::Off => "0", _ => "2" });
            let selection = if matches!(kind, ControlType::RadioButton | ControlType::TabItem)
                || layer == Some("dialog") && yes(&el, UIProperty::IsSelectionItemPatternAvailable) {
                el.get_pattern::<UISelectionItemPattern>().and_then(|p| p.is_selected()).ok()
            } else { None };
            node.selected = selection == Some(true);
            let held = match kind {
                ControlType::CheckBox => toggled(),
                ControlType::Button if !browser => toggled().inspect(|_| node.role = "switch".into()),
                ControlType::RadioButton | ControlType::TabItem => selection.map(|on| if on { "1" } else { "0" }),
                _ => None,
            };
            if let Some(held) = held.and_then(|v| crate::platform::held(&node.role, v)) { node.value = held.into(); }
            node.click = matches!(kind, ControlType::Button | ControlType::SplitButton | ControlType::Hyperlink | ControlType::MenuItem
                | ControlType::CheckBox | ControlType::RadioButton | ControlType::TabItem | ControlType::ListItem | ControlType::TreeItem);
            if !named && node.value.is_empty() && !node.click && !node.edit { continue; }
            if role.is_empty() && !node.click && !node.edit {
                if !matches!(kind, ControlType::Group | ControlType::Pane | ControlType::Window | ControlType::StatusBar) { continue; }
                node.role = "group".into();
            }
            node.focused = el.has_cached_keyboard_focus().unwrap_or(false);
            node.enabled = enabled;
            node.layer = layer;
            node.toolbar = browser && !within.web;
            node.rect = rect;
            node.key = key(&el).unwrap_or_else(|| format!("{role}:{name}"));
            if !each(&el, node, &boxes) { return Ok(false); }
        }
        Ok(true)
    }

    /// Search the whole window, off-screen content included.
    pub(super) fn search(&mut self, want: &dyn Fn(&Node) -> bool, most: usize) -> Result<(Vec<Node>, bool)> {
        self.confirm_identity()?;
        let _px = PhysicalPixels::new();
        let mut hits = vec![];
        let all = self.walk_all(Duration::from_secs(3), &mut |_, n, _| {
            if want(&n) {
                if hits.len() == most { return false; }
                hits.push(n);
            }
            true
        })?;
        Ok((hits, all))
    }

    /// All of the page, each thing with the boxes it is in. None when incomplete.
    pub(super) fn boxed(&mut self) -> Result<Option<Vec<(Node, Vec<usize>)>>> {
        self.confirm_identity()?;
        let _px = PhysicalPixels::new();
        let mut page = vec![];
        let all = self.walk_all(Duration::from_secs(3), &mut |_, n, boxes| {
            if !n.toolbar { page.push((n, boxes.to_vec())); }
            page.len() < 9000
        })?;
        Ok(all.then_some(page))
    }

    /// Scroll the `nth` matching element into view using UIA ScrollItemPattern.
    pub(super) fn bring_into_view(&mut self, want: &dyn Fn(&Node) -> bool, nth: usize) -> Result<Option<bool>> {
        self.confirm_identity()?;
        let _px = PhysicalPixels::new();
        let Some(view) = self.page.or_else(|| self.geometry()) else { return Ok(None) };
        let (mut here, mut side) = (vec![], vec![]);
        self.walk_all(Duration::from_millis(1500), &mut |el, n, _| {
            if let Some(r) = n.rect.filter(|r| (r[2] > 4. || r[3] > 4.) && want(&n)) {
                if beside(r, view) { side.push(el.clone()) } else { here.push(el.clone()) }
            }
            here.len() <= nth
        })?;
        let Some(el) = pick_nth(here, side, nth) else { return Ok(None) };
        let scrolled = el.get_pattern::<UIScrollItemPattern>().is_ok_and(|p| p.scroll_into_view().is_ok());
        Ok(bring_outcome(scrolled, || {
            let live_rect = || -> Option<Area> {
                let r = el.get_bounding_rectangle().ok()?;
                let (x, y) = (r.get_left() as f64, r.get_top() as f64);
                let (w, h) = (r.get_right() as f64 - x, r.get_bottom() as f64 - y);
                (w > 0. && h > 0.).then_some([x, y, w, h])
            };
            let mut last = None;
            for _ in 0..10 {
                let now = live_rect().filter(|&r| shown(r, view));
                if now.is_some() && now == last { return true; }
                last = now;
                std::thread::sleep(Duration::from_millis(40));
            }
            false
        }))
    }
}
