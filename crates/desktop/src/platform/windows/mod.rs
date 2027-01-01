//! Windows through UI Automation. Clicks, fills, focus and scrolling go through
//! UIA patterns, so they work without moving the mouse. Typing and key chords
//! need keyboard input, which Windows only delivers to the foreground window:
//! Openfall brings the attached window to the front first and refuses to type
//! if it cannot.
use super::{pointer, reading::*, Mouse, Point};
use crate::{
    engine::risk::Gesture, engine::session::Gate,
    platform::keys::{self, Key},
    engine::session::{Desktop, Node, Op, Result, Truncation},
    capture::shot::{mask, Rgb, SecureFields, Shot},
};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    rc::Rc,
    time::{Duration, Instant},
};
use uiautomation::{
    inputs::Keyboard,
    patterns::{
        UIExpandCollapsePattern, UIInvokePattern, UILegacyIAccessiblePattern, UIScrollItemPattern,
        UIScrollPattern, UIRangeValuePattern, UISelectionItemPattern, UISelectionPattern, UITextPattern,
        UITogglePattern, UIValuePattern,
    },
    core::UICacheRequest,
    types::{ControlType, ExpandCollapseState, ScrollAmount, ToggleState, UIProperty},
    UIAutomation, UIElement, UITreeWalker,
};

#[repr(C)]
struct LastInput {
    size: u32,
    time: u32,
}
#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> isize;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn AllowSetForegroundWindow(process: u32) -> i32;
    fn IsWindow(hwnd: isize) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn ShowWindowAsync(hwnd: isize, how: i32) -> i32;
    fn GetWindow(hwnd: isize, which: u32) -> isize;
    fn GetWindowLongPtrW(hwnd: isize, which: i32) -> isize;
    fn GetLastActivePopup(hwnd: isize) -> isize;
    fn GetShellWindow() -> isize;
    fn GetWindowTextLengthW(hwnd: isize) -> i32;
    fn GetWindowTextW(hwnd: isize, text: *mut u16, max: i32) -> i32;
    fn GetClassNameW(hwnd: isize, name: *mut u16, max: i32) -> i32;
    fn FindWindowExW(parent: isize, after: isize, class: *const u16, title: *const u16) -> isize;
    fn GetLastInputInfo(info: *mut LastInput) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount() -> u32;
}

#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Pt {
    x: i32,
    y: i32,
}
#[repr(C)]
#[derive(Default)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    image_size: u32,
    xppm: i32,
    yppm: i32,
    used: u32,
    important: u32,
    colors: [u32; 4],
}
#[repr(C)]
struct Input {
    kind: u32,
    // The native INPUT union is pointer-aligned on 64-bit Windows.
    data: InputData,
}
#[repr(C)]
union InputData {
    mouse: MouseInput,
    keyboard: KeyboardInput,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct KeyboardInput {
    vk: u16, scan: u16, flags: u32, time: u32, extra: usize,
}
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<Input>() == 40);
#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    data: u32,
    flags: u32,
    time: u32,
    extra: usize,
}
#[link(name = "user32")]
extern "system" {
    fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn PrintWindow(hwnd: isize, dc: isize, flags: u32) -> i32;
    fn GetWindowDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
    fn WindowFromPoint(p: Pt) -> isize;
    fn GetAncestor(hwnd: isize, flags: u32) -> isize;
    fn ScreenToClient(hwnd: isize, p: *mut Pt) -> i32;
    fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn GetCursorPos(p: *mut Pt) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
    fn SetThreadDpiAwarenessContext(context: isize) -> isize;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn CreateCompatibleBitmap(dc: isize, w: i32, h: i32) -> isize;
    fn SelectObject(dc: isize, obj: isize) -> isize;
    fn PatBlt(dc: isize, x: i32, y: i32, w: i32, h: i32, op: u32) -> i32;
    fn GetDIBits(dc: isize, bitmap: isize, start: u32, lines: u32, bits: *mut u8, info: *mut BitmapInfo, usage: u32) -> i32;
    fn DeleteObject(obj: isize) -> i32;
    fn DeleteDC(dc: isize) -> i32;
}
/// Physical pixels for this thread while alive, the same units UI Automation reports.
struct PhysicalPixels(isize);
impl PhysicalPixels {
    fn new() -> Self {
        // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
        Self(unsafe { SetThreadDpiAwarenessContext(-4) })
    }
}
impl Drop for PhysicalPixels {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}
fn owner(hwnd: isize) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetAncestor(hwnd, 2), &mut pid) };
    pid
}
fn covered_by(hwnd: isize, pid: u32, at: Pt) -> Option<String> {
    let top = unsafe { GetAncestor(WindowFromPoint(at), 2) };
    let who = owner(top);
    (top != hwnd || who != pid).then(|| process(who).ok().and_then(|(_, p)| {
        Some(app_name(p.file_stem()?.to_str()?, ""))
    }).unwrap_or_default())
}

fn raise_for_pointer(hwnd: isize, pid: u32) {
    use ::windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE}};
    if owner(hwnd) == pid {
        unsafe { let _ = SetWindowPos(HWND(hwnd as *mut _), None, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE); }
    }
}

/// The window that this one belongs to, as a dialog does. 0 for one that stands on its own.
fn belongs_to(hwnd: isize) -> isize { unsafe { GetWindow(hwnd, 4) } } // GW_OWNER
fn class(hwnd: isize) -> String {
    let mut name = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..n.max(0) as usize])
}
fn window_title(hwnd: isize) -> String {
    let mut name = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..n.max(0) as usize])
}
fn frame_of(hwnd: isize) -> Option<[f64; 4]> {
    let _px = PhysicalPixels::new();
    let mut r = Rect::default();
    (unsafe { GetWindowRect(hwnd, &mut r) } != 0).then(|| {
        [r.left as f64, r.top as f64, (r.right-r.left) as f64, (r.bottom-r.top) as f64]
    })
}
/// When a process started, and the program file it runs.
fn process(pid: u32) -> Result<(u64, PathBuf)> {
    use ::windows::{core::PWSTR, Win32::{Foundation::{CloseHandle, FILETIME}, System::Threading::*}};
    use std::os::windows::ffi::OsStringExt;
    let mut start = FILETIME::default();
    let mut path = vec![0u16; 32768];
    let mut n = path.len() as u32;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(err)?;
        let times = GetProcessTimes(h, &mut start, &mut FILETIME::default(), &mut FILETIME::default(), &mut FILETIME::default());
        let image = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        times.and(image).map_err(err)?;
    }
    Ok(((start.dwHighDateTime as u64) << 32 | start.dwLowDateTime as u64, std::ffi::OsString::from_wide(&path[..n as usize]).into()))
}
/// Who started a process, when, and the program file it runs.
pub(super) fn running(pid: u32) -> Option<(u32, u64, PathBuf)> {
    use ::windows::Win32::{Foundation::CloseHandle, System::Diagnostics::ToolHelp::*};
    let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let parent = unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut more = Process32FirstW(all, &mut entry).is_ok();
        while more && entry.th32ProcessID != pid { more = Process32NextW(all, &mut entry).is_ok(); }
        let _ = CloseHandle(all);
        more.then_some(entry.th32ParentProcessID)?
    };
    process(pid).ok().map(|(started, path)| (parent, started, path))
}
/// Puts a window in front of the others, with the keyboard.
pub(crate) fn bring(window: isize) {
    unsafe {
        if GetForegroundWindow() == window { return; }
        SetForegroundWindow(window);
        if GetForegroundWindow() == window { return; }
        // Windows allows that only to the app in front, and to whoever had the last input: a mouse move by nothing.
        let _ = input::mouse(1);
        SetForegroundWindow(window);
    }
}
/// Gives the keyboard back to the window that had it before the island: the topmost of the others, or the desktop.
pub(crate) fn give_back() {
    // The task that starts now may put what it opens in front, also of a window of the administrator.
    unsafe { AllowSetForegroundWindow(u32::MAX) };
    let other = tree::windows(false).into_iter().next().map_or(0, |w| w.hwnd);
    // Our own settings are a window like any other, and may be the one that was in front. The island and what hangs
    // from it are not: they have no place among the windows of the taskbar.
    let (me, mut w) = (std::process::id(), unsafe { GetWindow(GetForegroundWindow(), 0) }); // GW_HWNDFIRST
    while w != 0 && w != other {
        if unsafe { IsWindowVisible(w) != 0 && IsIconic(w) == 0 && GetWindowLongPtrW(w, -20) & 0x80 == 0 } && owner(w) == me { break; } // GWL_EXSTYLE, WS_EX_TOOLWINDOW
        w = unsafe { GetWindow(w, 2) }; // GW_HWNDNEXT
    }
    let w = if w == 0 { other } else { w };
    if w == 0 { return; }
    unsafe {
        let top = GetLastActivePopup(w);
        bring(if top == 0 { w } else { top });
    }
}
pub fn doctor() -> Result<String> {
    let ui = api()?;
    ui.get_root_element().map_err(err)?;
    Ok("UI Automation: connected".into())
}

#[derive(Default)]
pub struct Native {
    menus: super::menu::native::Snapshot,
    pub(super) bound: Option<super::Identity>,
    gecko: bool,
    secure: SecureFields,
    api: Option<UIAutomation>,
    /// The window that is read and typed into.
    hwnd: isize,
    /// The window it belongs to, to go back to when a dialog closes.
    main: isize,
    pid: u32,
    name: String,
    title: String,
    /// Several apps share this process, so another window of it may be another app.
    shared: bool,
    /// Since when a browser may still be building the tree of its page.
    wait: Option<Instant>,
    /// The last read found no web page, or an empty one.
    no_page: bool,
    /// See `Desktop::soft_breaks`.
    soft: bool,
    /// Where that page is seen, without the bars of its browser.
    page: Option<Area>,
    left_out: Truncation,
    handles: Vec<UIElement>,
    /// Cached visible Document element for the currently attached window (address is never cached).
    doc: std::cell::RefCell<Option<(isize, UIElement)>>,
}

impl Native {
    fn geometry(&self) -> Option<[f64; 4]> { frame_of(self.hwnd) }
    /// The window of the app that is in use now: the attached one, or a dialog or a new window of
    /// the same process that has come in front of it.
    fn live(&self) -> isize {
        let mine = |w: isize| w != 0 && unsafe { IsWindowVisible(w) } != 0 && owner(w) == self.pid;
        let front = unsafe { GetForegroundWindow() };
        // The desktop and the task bar belong to the same process as the windows with folders.
        let apart = |w: isize| w == unsafe { GetShellWindow() } || unsafe { GetWindowTextLengthW(w) } == 0 && belongs_to(w) == 0;
        if front == self.hwnd || !self.shared && mine(front) && !apart(front) { return front; }
        // Openfall itself or another app is in front: then it is the dialog that was used last.
        for w in [self.hwnd, self.main] {
            let last = unsafe { GetLastActivePopup(GetAncestor(w, 3)) }; // GA_ROOTOWNER
            if let Some(w) = [last, w].into_iter().find(|w| mine(*w)) { return w; }
        }
        self.hwnd
    }
    /// Go on in the window that is in use now.
    fn follow(&mut self) {
        let now = self.live();
        if now == self.hwnd { return; }
        self.menus = Default::default();
        self.hwnd = now;
        if belongs_to(now) == 0 { self.main = now; }
        self.title = clean(&window_title(now));
        self.secure = SecureFields::default();
        self.handles.clear();
        self.doc.borrow_mut().take();
    }
    pub fn identity(&self) -> Result<super::Identity> {
        let hwnd = self.live();
        let rect = frame_of(hwnd).ok_or("The window closed. Observe again.")?;
        if self.pid == 0 || owner(hwnd) != self.pid {
            return Err("Cannot verify the attached window".into());
        }
        let (started, program) = process(self.pid)?;
        crate::ui::show::track(rect);
        Ok(super::Identity::new(self.pid, started, program, hwnd.to_string()))
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn chords() {
        assert_eq!(super::chord("cmd+t").unwrap(), "{ctrl}(t)");
        assert_eq!(super::chord("enter").unwrap(), "{ENTER}");
        assert_eq!(super::chord("ctrl+shift+tab").unwrap(), "{ctrl}{shift}({TAB})");
    }
}

/// The window in front that is not ours.
pub(crate) fn front_frame() -> Option<[f64; 4]> {
    let mut w = unsafe { GetForegroundWindow() };
    for _ in 0..300 {
        if w == 0 { return None; }
        if unsafe { IsWindowVisible(w) != 0 && IsIconic(w) == 0 && w != GetShellWindow() } && !arrange::is_openfall_hwnd(w) && !arrange::is_cloaked(w) {
            if let Some(r) = frame_of(w).filter(|r| r[2] >= 200. && r[3] >= 150.) { return Some(r); }
        }
        w = unsafe { GetWindow(w, 2) }; // GW_HWNDNEXT
    }
    None
}
pub(crate) fn pointer_at() -> Option<[f64; 2]> {
    let _px = PhysicalPixels::new();
    let mut at = Pt::default();
    (unsafe { GetCursorPos(&mut at) } != 0).then(|| [at.x.into(), at.y.into()])
}
/// How long nobody has touched the mouse or a key.
pub(crate) fn untouched() -> Option<std::time::Duration> {
    let mut info = LastInput { size: std::mem::size_of::<LastInput>() as u32, time: 0 };
    if unsafe { GetLastInputInfo(&mut info) } == 0 { return None; }
    Some(std::time::Duration::from_millis(unsafe { GetTickCount() }.wrapping_sub(info.time) as u64))
}

pub fn displays() -> Vec<(String, [f64; 4])> {
    use ::windows::{core::BOOL, Win32::{Foundation::{LPARAM, RECT}, Graphics::Gdi::*}};
    unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of_val(&info) as u32;
        if GetMonitorInfoW(m, &mut info.monitorInfo).as_bool() {
            let id = String::from_utf16_lossy(&info.szDevice).trim_end_matches('\0').to_owned();
            let r = info.monitorInfo.rcMonitor;
            let out = &mut *(data.0 as *mut Vec<(String, [f64; 4])>);
            out.push((id, [r.left as f64, r.top as f64, (r.right-r.left) as f64, (r.bottom-r.top) as f64]));
        }
        BOOL(1)
    }
    let _px = PhysicalPixels::new();
    let mut out = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(std::ptr::addr_of_mut!(out) as isize)); }
    out
}

mod rules;
use rules::*;
pub(crate) use rules::pick_monitor;

mod tree;
use tree::*;

mod input;
use input::*;

mod layout;
use layout::*;

mod capture;
pub(crate) use capture::whole_screen;
/// Waits until Ctrl, Alt and the Windows keys are let go.
pub(crate) fn keys_let_go() {
    #[link(name = "user32")]
    extern "system" { fn GetAsyncKeyState(key: i32) -> i16; }
    let began = std::time::Instant::now();
    while began.elapsed().as_secs() < 120 && [0x11, 0x12, 0x5B, 0x5C].iter().any(|k| unsafe { GetAsyncKeyState(*k) } < 0) { std::thread::sleep(std::time::Duration::from_millis(20)); }
}

mod apps;
pub use apps::*;

mod desktop;

mod arrange;

mod hands;

/// Bring the app with this process id to the front (the browser does it itself here).
#[cfg_attr(not(feature = "realtime"), allow(dead_code))]
pub fn activate_pid(_pid: i32) {}

pub(crate) fn front_app() -> Option<String> {
    let fg = unsafe { GetForegroundWindow() };
    windows(false).into_iter().find(|w| w.hwnd == fg).map(|w| w.name)
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(callback: unsafe extern "system" fn(isize, isize) -> i32, data: isize) -> i32;
    fn GetWindowDisplayAffinity(hwnd: isize, affinity: *mut u32) -> i32;
    fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
}

const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;

#[derive(Default)]
pub(crate) struct RecordingPrivacy {
    names: std::collections::HashMap<(isize, u32), String>,
    own: std::collections::HashMap<isize, u32>,
    sites: std::collections::HashMap<(isize, u32, String), String>,
}
impl Drop for RecordingPrivacy {
    fn drop(&mut self) {
        for (&hwnd, &old) in &self.own {
            if owner(hwnd) == std::process::id() {
                unsafe {
                    SetWindowDisplayAffinity(hwnd, old);
                }
            }
        }
    }
}
impl RecordingPrivacy {
    pub(crate) fn allowed(&mut self, target: Option<isize>, rules: &crate::keep_out::Rules) -> bool {
        unsafe extern "system" fn collect(hwnd: isize, data: isize) -> i32 {
            unsafe {
                (*(data as *mut Vec<isize>)).push(hwnd);
            }
            1
        }
        let mut windows: Vec<isize> = Vec::new();
        if unsafe { EnumWindows(collect, &mut windows as *mut _ as isize) } == 0 {
            return false;
        }
        let mut allowed = target.is_none_or(|h| windows.contains(&h));
        let mut sites = std::collections::HashMap::new();
        let mut names = std::collections::HashMap::new();
        for hwnd in windows {
            let pid = owner(hwnd);
            if pid == std::process::id() {
                if !self.own.contains_key(&hwnd) {
                    let mut old = 0;
                    if unsafe { GetWindowDisplayAffinity(hwnd, &mut old) != 0 && SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) != 0 } {
                        self.own.insert(hwnd, old);
                    } else if target.is_none() && unsafe { IsWindowVisible(hwnd) != 0 } {
                        allowed = false;
                    }
                }
                continue;
            }
            if target.map_or_else(|| unsafe { IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 }, |h| h != hwnd) {
                continue;
            }
            let title = window_title(hwnd);
            if crate::engine::session::place::private_words(&title) {
                allowed = false;
                continue;
            }
            if !rules.active() {
                continue;
            }
            let name = self.names.remove(&(hwnd, pid)).or_else(|| {
                process(pid).ok()?.1.file_stem().map(|s| s.to_string_lossy().into_owned())
            }).unwrap_or_default();
            if !name.is_empty() { names.insert((hwnd, pid), name.clone()); }
            if rules.app(&name).is_err() {
                allowed = false;
                continue;
            }
            if rules.sites() && super::is_browser(&name) {
                let key = (hwnd, pid, title);
                let url = self.sites.remove(&key).or_else(|| {
                    let app = Native { hwnd, name, api: tree::api().ok(), ..Default::default() };
                    app.document_url()
                });
                if let Some(url) = url {
                    allowed &= rules.url(&url).is_ok();
                    sites.insert(key, url);
                } else {
                    allowed = false;
                }
            }
        }
        self.names = names;
        self.sites = sites;
        allowed
    }
}
