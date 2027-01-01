use super::*;
use crate::platform::arrange::{adjusted, near, plan, request, Entry, Layout, Rect};
pub(super) use crate::platform::arrange::Placement;

#[link(name = "user32")]
extern "system" {
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn IsZoomed(hwnd: isize) -> i32;
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(hwnd: isize, attr: u32, out: *mut super::Rect, size: u32) -> i32;
}

const SW_RESTORE: i32 = 9;
const SWP_ASYNCWINDOWPOS: u32 = 0x4000;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;

fn dwm_frame_of(hwnd: isize) -> Option<Rect> {
    let _px = PhysicalPixels::new();
    let mut r = super::Rect::default();
    let hr = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r, std::mem::size_of::<super::Rect>() as u32) };
    (hr >= 0).then(|| [r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64])
}

fn visible_frame_of(hwnd: isize) -> Option<Rect> {
    dwm_frame_of(hwnd).or_else(|| frame_of(hwnd))
}

/// Windows keeps some windows of closed apps and of other desktops, and only does not show them.
pub(super) fn is_cloaked(hwnd: isize) -> bool {
    let mut r = super::Rect::default();
    // DWMWA_CLOAKED fills only the first number.
    unsafe { DwmGetWindowAttribute(hwnd, 14, &mut r, 4) >= 0 && r.left != 0 }
}

pub(super) fn is_openfall_hwnd(hwnd: isize) -> bool {
    if hwnd == 0 { return false; }
    let pid = owner(hwnd);
    if pid == 0 { return false; }
    if pid == std::process::id() { return true; }
    process(pid).ok()
        .and_then(|(_, p)| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .is_some_and(|exe| exe.starts_with("openfall"))
}

/// Monitor work areas (excluding taskbar), in physical pixels.
fn screens() -> Option<Vec<Rect>> {
    use ::windows::{core::BOOL, Win32::{Foundation::{LPARAM, RECT}, Graphics::Gdi::*}};
    unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let mut info = MONITORINFO::default();
        info.cbSize = std::mem::size_of_val(&info) as u32;
        if GetMonitorInfoW(m, &mut info).as_bool() {
            let r = info.rcWork;
            let (w, h) = ((r.right - r.left) as f64, (r.bottom - r.top) as f64);
            if w > 0. && h > 0. {
                let out = &mut *(data.0 as *mut Vec<Rect>);
                out.push([r.left as f64, r.top as f64, w, h]);
            }
        }
        BOOL(1)
    }
    let _px = PhysicalPixels::new();
    let mut out = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(std::ptr::addr_of_mut!(out) as isize)); }
    (!out.is_empty()).then_some(out)
}

pub(super) fn run(desk: &Native, words: &str, gate: &dyn Gate, adjust: Option<(Placement, f64)>) -> Option<Result<(String, Option<Placement>)>> {
    let words = words.trim().trim_end_matches('.').to_lowercase();
    let layout = if adjust.is_some() { Layout::Full } else { request(&words)? };
    let ui = api().ok()?;
    let mut wins: Vec<(Win, Rect)> = windows(&ui, false).into_iter().filter_map(|w| {
        if matches!(layout, Layout::Pair(..)) && !ordinary(&w) { return None; }
        let rect = visible_frame_of(w.hwnd)?;
        (rect[2] > 0. && rect[3] > 0.).then_some((w, rect))
    }).collect();
    if wins.is_empty() { return None; }
    if matches!(layout, Layout::Full | Layout::Other(_) | Layout::Single { app: None, .. } | Layout::Away(None)) && adjust.is_none() {
        let fg = unsafe { GetForegroundWindow() };
        // One that is pinned on top of all others is listed before the one they work in.
        if let Some(at) = wins.iter().position(|(w, _)| w.hwnd == fg) { wins[..=at].rotate_right(1); }
        if fg != wins[0].0.hwnd && !is_openfall_hwnd(fg) { return None; }
        if desk.hwnd != 0 {
            desk.confirm_identity().ok()?;
            if desk.hwnd != wins[0].0.hwnd { return None; }
        }
    }
    let away = matches!(layout, Layout::Away(_));
    let entries: Vec<Entry> = wins.iter().map(|(w, rect)| Entry {
        name: w.name.clone(),
        title: w.title.clone(),
        number: w.hwnd as u32,
        rect: *rect,
    }).collect();
    let area = screens()?;
    let planned = match adjust {
        Some((p, f)) => {
            let i = entries.iter().position(|w| w.number == p.number)?;
            vec![(i, adjusted(p, f, &entries[i], &area)?)]
        }
        None => plan(layout, &entries, &area)?,
    };
    let mut jobs = Vec::with_capacity(planned.len());
    for (i, target) in planned {
        let (win, old) = &wins[i];
        if crate::keep_out::rules().app(&win.name).is_err() {
            return Some(Err(crate::keep_out::BLOCKED.into()));
        }
        jobs.push((win.hwnd, *old, target));
    }
    Some((|| {
        gate.settle()?;
        if away {
            for &(hwnd, ..) in &jobs {
                gate.check()?;
                unsafe { ShowWindowAsync(hwnd, 6); } // SW_MINIMIZE
                let end = std::time::Instant::now() + std::time::Duration::from_millis(800);
                while unsafe { IsIconic(hwnd) } == 0 {
                    if std::time::Instant::now() >= end { return Err("The window did not go away.".into()); }
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            }
            return Ok(("Minimized it 👍".into(), None));
        }
        let _px = PhysicalPixels::new();
        for &(hwnd, old, target) in &jobs {
            gate.check()?;
            if !visible_frame_of(hwnd).is_some_and(|r| near(r, old)) {
                return Err("A window moved during arrangement.".into());
            }
            if unsafe { IsZoomed(hwnd) } != 0 {
                unsafe { ShowWindowAsync(hwnd, SW_RESTORE); }
                let end = Instant::now() + Duration::from_millis(600);
                while unsafe { IsZoomed(hwnd) } != 0 {
                    gate.check()?;
                    if Instant::now() >= end { return Err("The window stayed maximized.".into()); }
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
            let border = frame_of(hwnd).and_then(|wr| dwm_frame_of(hwnd).map(|vr| border_insets(wr, vr))).unwrap_or([0.; 4]);
            let [x, y, w, h] = with_border(target, border);
            unsafe {
                if SetWindowPos(hwnd, 0, x.round() as i32, y.round() as i32, w.round() as i32, h.round() as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) == 0 {
                    return Err("A window refused the new layout.".into());
                }
            }
        }
        let close = |a: Rect, b: Rect| a.into_iter().zip(b).all(|(x, y)| (x - y).abs() <= 16.);
        let end = Instant::now() + Duration::from_millis(600);
        while jobs.iter().any(|&(hwnd, _, target)| !visible_frame_of(hwnd).is_some_and(|r| close(r, target))) {
            gate.check()?;
            if Instant::now() >= end { return Err("Could not verify every window's position and size.".into()); }
            std::thread::sleep(Duration::from_millis(15));
        }
        Ok(if jobs.len() == 1 {
            let (hwnd, before, after) = jobs[0];
            ("Window placed.".into(), Some(Placement { number: hwnd as u32, before, after }))
        } else {
            (format!("Arranged {} windows.", jobs.len()), None)
        })
    })())
}
