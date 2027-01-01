//! Openfall's windows on Windows. What egui hands out is drawn by hand (`paper.rs`) and given to Windows as a finished
//! picture. The usual way lets the graphics driver paint. Real ones turn a see-through window black, take one as large as
//! the screen for a game in full screen, and flicker when other windows change.
use super::paper::{self, Paper, Sheets};
use eframe::egui::{self, ImmediateViewport, Pos2, Rect, Vec2, ViewportBuilder, ViewportCommand, ViewportId, ViewportInfo};
use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc, time::{Duration, Instant}};
use windows::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
    Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, MonitorFromRect, MonitorFromWindow, ReleaseDC, SelectObject, SRCCOPY,
        AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, MONITOR_DEFAULTTONEAREST,
    },
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, UpdateLayeredWindow, GWL_EXSTYLE, STYLESTRUCT, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER, ULW_ALPHA, WM_STYLECHANGING, WS_EX_LAYERED,
        },
    },
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowId},
};

/// No screen shows more pictures than this, and drawing them would only cost power.
const PACE: Duration = Duration::from_millis(15);

struct Again { of: ViewportId, at: Instant, pass: u64 }

/// The dots a window is drawn on. They only ever grow.
struct Board { dc: HDC, bitmap: HBITMAP, before: HGDIOBJ, dots: *mut [u8; 4], wide: usize, high: usize }
impl Board {
    fn new(wide: usize, high: usize) -> Option<Self> {
        let info = info(wide, high);
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut dots = std::ptr::null_mut();
            match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut dots, None, 0) {
                Ok(bitmap) if !dots.is_null() => Some(Self { dc, before: SelectObject(dc, bitmap.into()), bitmap, dots: dots.cast(), wide, high }),
                _ => { let _ = DeleteDC(dc); None }
            }
        }
    }
    fn paper(&mut self, wide: usize, high: usize, from: [i32; 2]) -> Paper<'_> {
        let dots = unsafe { let _ = GdiFlush(); std::slice::from_raw_parts_mut(self.dots, self.wide * self.high) };
        Paper { dots, row: self.wide, wide: wide.min(self.wide), high: high.min(self.high), from }
    }
}
impl Drop for Board {
    fn drop(&mut self) { unsafe { SelectObject(self.dc, self.before); let _ = DeleteObject(self.bitmap.into()); let _ = DeleteDC(self.dc); } }
}
fn info(wide: usize, high: usize) -> BITMAPINFO {
    BITMAPINFO {
        // Less than nought: the first line is the upper one.
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide as i32, biHeight: -(high as i32), biPlanes: 1, biBitCount: 32, ..Default::default() },
        ..Default::default()
    }
}

/// See-through, and no app of its own: neither in the taskbar nor among the windows that Alt and Tab show.
fn floating(style: u32) -> u32 { (style | WS_EX_LAYERED.0 | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0 }

/// The usual way presses Alt to be allowed this, and the app in front would show the letters of its menu.
fn to_front(window: HWND) {
    #[link(name = "user32")]
    extern "system" { fn mouse_event(flags: u32, x: u32, y: u32, data: u32, extra: usize); }
    unsafe {
        if GetForegroundWindow() == window { return; }
        let _ = SetForegroundWindow(window);
        if GetForegroundWindow() == window { return; }
        // Windows allows it to whoever had the last input: a mouse move by nothing.
        mouse_event(1, 0, 0, 0, 0);
        let _ = SetForegroundWindow(window);
    }
}

/// Without this the style is lost whenever the window library writes its own, and with it the picture.
unsafe extern "system" fn stays_layered(window: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_STYLECHANGING && w.0 as i32 == GWL_EXSTYLE.0 {
        if let Some(style) = unsafe { (l.0 as *mut STYLESTRUCT).as_mut() } { style.styleNew = floating(style.styleNew); }
    }
    unsafe { DefSubclassProc(window, msg, w, l) }
}

/// One window of Openfall.
struct Pane {
    window: Window,
    state: egui_winit::State,
    info: ViewportInfo,
    builder: ViewportBuilder,
    parent: ViewportId,
    /// See-through: Windows gets place, size and picture in one step, so nothing half done is ever seen.
    clear: bool,
    /// Nobody can click it. Then only the part with something on it is a window at all, however large the place is.
    ghost: bool,
    /// Where such a window is, or is to be with the next picture: left, top, width, height.
    place: [i32; 4],
    moved: bool,
    shown: bool,
    /// Put away by the person. Without a button in the taskbar there is nothing to be minimized to.
    away: bool,
    board: Option<Board>,
    tiles: paper::Tiles,
    last: Option<(Vec<egui::ClippedPrimitive>, u64, [i32; 4])>,
}

impl Pane {
    fn new(ctx: &egui::Context, events: &ActiveEventLoop, id: ViewportId, parent: ViewportId, builder: ViewportBuilder) -> Result<Self, String> {
        let clear = builder.transparent == Some(true);
        // It is seen as soon as something is on it.
        let first = builder.clone().with_visible(false).with_transparent(false);
        let window = egui_winit::create_window(ctx, events, &first).map_err(|e| e.to_string())?;
        let state = egui_winit::State::new(ctx.clone(), id, events, Some(window.scale_factor() as f32), events.system_theme(), Some(8192));
        let mut pane = Self { window, state, info: ViewportInfo::default(), parent, clear, ghost: builder.mouse_passthrough == Some(true) && id != ViewportId::from_hash_of(super::FLIGHT), builder, place: [0; 4], moved: false, shown: false, away: false, board: None, tiles: Default::default(), last: None };
        if clear {
            let h = pane.hwnd();
            unsafe {
                let _ = SetWindowSubclass(h, Some(stays_layered), 1, 0);
                SetWindowLongPtrW(h, GWL_EXSTYLE, floating(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32) as isize);
            }
            pane.place = pane.real();
        }
        egui_winit::update_viewport_info(&mut pane.info, ctx, &pane.window, true);
        Ok(pane)
    }
    fn hwnd(&self) -> HWND {
        match self.window.window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Win32(h)) => HWND(h.hwnd.get() as *mut _), _ => HWND::default() }
    }
    fn real(&self) -> [i32; 4] {
        let mut r = RECT::default();
        unsafe { let _ = GetWindowRect(self.hwnd(), &mut r); }
        [r.left, r.top, r.right - r.left, r.bottom - r.top]
    }
    fn scale(&self, ctx: &egui::Context) -> f32 { egui_winit::pixels_per_point(ctx, &self.window) }

    fn input(&mut self, ctx: &egui::Context) -> egui::RawInput {
        egui_winit::update_viewport_info(&mut self.info, ctx, &self.window, false);
        let mut raw = self.state.take_egui_input(&self.window);
        if self.clear {
            self.info.minimized = Some(self.away);
            // The person may have moved it.
            if !self.moved && !self.ghost && self.info.minimized != Some(true) { self.place = self.real(); }
            let k = self.scale(ctx);
            let [x, y, w, h] = self.place.map(|n| n as f32 / k);
            let at = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
            (self.info.inner_rect, self.info.outer_rect) = (Some(at), Some(at));
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, at.size()));
        }
        raw
    }

    /// Place and size of a see-through window wait for the next picture. Says whether they are new.
    fn command(&mut self, ctx: &egui::Context, all: Vec<ViewportCommand>) -> bool {
        let k = self.scale(ctx);
        let mut to = self.place;
        let mut rest = Vec::new();
        let mut focus = false;
        for c in all {
            match c {
                ViewportCommand::OuterPosition(p) if self.clear => (to[0], to[1]) = ((p.x * k).round() as i32, (p.y * k).round() as i32),
                ViewportCommand::InnerSize(s) if self.clear => (to[2], to[3]) = ((s.x * k).round().max(1.) as i32, (s.y * k).round().max(1.) as i32),
                ViewportCommand::Transparent(_) => {}
                ViewportCommand::Minimized(away) if self.clear => if self.away != away { self.away = away; self.window.set_visible(!away); },
                ViewportCommand::Focus => focus = true,
                c => rest.push(c),
            }
        }
        if !rest.is_empty() { egui_winit::process_viewport_commands(ctx, &mut self.info, rest, &self.window, &mut Default::default()); }
        if focus && self.window.is_visible() != Some(false) { to_front(self.hwnd()); }
        if to == self.place { return false; }
        (self.place, self.moved) = (to, true);
        let at = RECT { left: to[0], top: to[1], right: to[0] + to[2], bottom: to[1] + to[3] };
        // On another screen everything may have another size: Windows has to hear of that first.
        unsafe {
            if MonitorFromRect(&at, MONITOR_DEFAULTTONEAREST) != MonitorFromWindow(self.hwnd(), MONITOR_DEFAULTTONEAREST) {
                let _ = SetWindowPos(self.hwnd(), None, to[0], to[1], 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER);
            }
        }
        true
    }

    fn paint(&mut self, parts: Vec<egui::ClippedPrimitive>, sheets: &Sheets, k: f32) {
        let size = self.window.inner_size();
        let [x, y, wide, high] = if self.clear { self.place } else { [0, 0, size.width as i32, size.height as i32] };
        if wide <= 0 || high <= 0 || self.info.minimized == Some(true) { return; }
        // Left, top, width and height of what is really a window.
        let part = if self.ghost && self.clear { paper::bounds(&parts, k, [wide, high]).map_or([0, 0, 1, 1], |b| [b[0], b[1], b[2] - b[0], b[3] - b[1]]) } else { [0, 0, wide, high] };
        let at = [x + part[0], y + part[1], part[2], part[3]];
        let same = self.last.as_ref().is_some_and(|(old, n, was)| *n == sheets.changes && *was == at && paper::same(old, &parts));
        if !same {
            let (w, h) = (part[2] as usize, part[3] as usize);
            if self.board.as_ref().is_none_or(|b| b.wide < w || b.high < h) {
                let (bw, bh) = self.board.take().map_or((0, 0), |b| (b.wide, b.high));
                self.tiles.forget();
                self.board = Board::new(w.max(bw), h.max(bh));
            }
            let Some(board) = &mut self.board else { return };
            self.tiles.paint(board.paper(w, h, [part[0], part[1]]), if self.clear { [0; 4] } else { [0, 0, 0, 255] }, &parts, sheets, k);
            self.show(at);
            self.last = Some((parts, sheets.changes, at));
        }
        self.moved = false;
        if !self.shown { self.shown = true; if self.builder.visible != Some(false) { self.window.set_visible(true); } }
    }

    fn show(&self, [x, y, w, h]: [i32; 4]) {
        let (window, Some(board)) = (self.hwnd(), &self.board) else { return };
        unsafe {
            if self.clear {
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                let _ = UpdateLayeredWindow(window, None, Some(&POINT { x, y }), Some(&SIZE { cx: w, cy: h }), Some(board.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                // The place for the pointer inside has to follow the size.
                if self.last.as_ref().is_none_or(|(_, _, was)| was[2..] != [w, h]) {
                    let _ = SetWindowPos(window, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOREDRAW | SWP_NOSIZE | SWP_NOZORDER);
                }
            } else {
                let dc = GetDC(Some(window));
                let _ = BitBlt(dc, 0, 0, w, h, Some(board.dc), 0, 0, SRCCOPY);
                ReleaseDC(Some(window), dc);
            }
        }
    }
}

#[derive(Default)]
struct Stage { panes: HashMap<ViewportId, Pane>, sheets: Sheets }
type Shared = Rc<RefCell<Stage>>;

thread_local! { static EVENTS: Cell<Option<*const ActiveEventLoop>> = const { Cell::new(None) }; }
/// New windows can only be made while an event is worked on.
struct During;
impl During { fn new(e: &ActiveEventLoop) -> Self { EVENTS.with(|c| c.set(Some(e))); Self } }
impl Drop for During { fn drop(&mut self) { EVENTS.with(|c| c.set(None)); } }

/// A window inside another one's turn: the settings, the welcome, a card.
fn inner(ctx: &egui::Context, stage: &Shared, born: Instant, view: ImmediateViewport<'_>) {
    let ImmediateViewport { ids, builder, mut viewport_ui_cb } = view;
    let raw = {
        let mut s = stage.borrow_mut();
        let known = s.panes.contains_key(&ids.this);
        if known {
            let Some(pane) = s.panes.get_mut(&ids.this) else { return };
            let (news, _) = pane.builder.patch(builder);
            pane.command(ctx, news);
        } else {
            let Some(events) = EVENTS.with(Cell::get) else { return };
            // Lives as long as the event that is being worked on, and this is called from there.
            match Pane::new(ctx, unsafe { &*events }, ids.this, ids.parent, builder) {
                Ok(pane) => { s.panes.insert(ids.this, pane); }
                Err(e) => { eprintln!("A window could not be opened: {e}"); return; }
            }
        }
        let Some(pane) = s.panes.get_mut(&ids.this) else { return };
        let mut raw = pane.input(ctx);
        raw.time = Some(born.elapsed().as_secs_f64());
        raw.viewports = s.panes.iter().map(|(id, p)| (*id, p.info.clone())).collect();
        raw
    };
    let out = ctx.run(raw, |ctx| viewport_ui_cb(ctx));
    finish(ctx, stage, ids.this, out);
}

/// Shows what a turn has given. Says whether the window is to be asked again at once, because its place is new.
fn finish(ctx: &egui::Context, stage: &Shared, id: ViewportId, out: egui::FullOutput) -> bool {
    let mut s = stage.borrow_mut();
    let s = &mut *s;
    s.sheets.take(&out.textures_delta);
    let parts = ctx.tessellate(out.shapes, out.pixels_per_point);
    if let Some(p) = s.panes.get_mut(&id) { p.info.events.clear(); }
    let mut again = false;
    for (of, view) in out.viewport_output {
        let Some(p) = s.panes.get_mut(&of) else { continue };
        again |= p.command(ctx, view.commands) && of == id;
    }
    if let Some(p) = s.panes.get_mut(&id) {
        p.state.handle_platform_output(&p.window, out.platform_output);
        // Drawn for the old size: the next turn, a moment later, brings the picture that fits.
        if !again { p.paint(parts, &s.sheets, out.pixels_per_point); }
    }
    s.sheets.free(&out.textures_delta);
    again
}

struct Run {
    title: &'static str,
    builder: Option<ViewportBuilder>,
    make: Option<eframe::AppCreator<'static>>,
    app: Option<Box<dyn eframe::App>>,
    frame: eframe::Frame,
    ctx: egui::Context,
    stage: Shared,
    born: Instant,
    /// When there is something new to draw.
    due: Option<Instant>,
    drawn: Option<Instant>,
    failed: Option<String>,
}

impl Run {
    fn ask(&mut self, at: Instant) { self.due = Some(self.due.map_or(at, |d| d.min(at))); }
    fn stop(&mut self, events: &ActiveEventLoop) { self.app = None; self.stage.borrow_mut().panes.clear(); events.exit(); }

    fn turn(&mut self, events: &ActiveEventLoop) {
        let _during = During::new(events);
        self.due = None;
        // A new place asks for one more turn. More than a few would be a quarrel about it.
        for n in 0..4 {
            let Some(app) = &mut self.app else { return };
            let raw = {
                let mut s = self.stage.borrow_mut();
                let Some(pane) = s.panes.get_mut(&ViewportId::ROOT) else { return };
                let mut raw = pane.input(&self.ctx);
                raw.time = Some(self.born.elapsed().as_secs_f64());
                raw.viewports = s.panes.iter().map(|(id, p)| (*id, p.info.clone())).collect();
                raw
            };
            let mut closes = false;
            let frame = &mut self.frame;
            let mut out = self.ctx.run(raw, |ctx| { app.update(ctx, frame); closes = ctx.input(|i| i.viewport().close_requested()); });
            let canceled = out.viewport_output.get(&ViewportId::ROOT).is_some_and(|v| v.commands.contains(&ViewportCommand::CancelClose));
            if closes && !canceled { self.stop(events); return; }
            self.stage.borrow_mut().panes.retain(|id, _| out.viewport_output.contains_key(id));
            if n == 3 { if let Some(v) = out.viewport_output.get_mut(&ViewportId::ROOT) { v.commands.retain(|c| !matches!(c, ViewportCommand::OuterPosition(_) | ViewportCommand::InnerSize(_))); } }
            if !finish(&self.ctx, &self.stage, ViewportId::ROOT, out) { break; }
        }
        self.drawn = Some(Instant::now());
    }
}

impl ApplicationHandler<Again> for Run {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        let (Some(builder), Some(make)) = (self.builder.take(), self.make.take()) else { return };
        let first = Pane::new(&self.ctx, events, ViewportId::ROOT, ViewportId::ROOT, builder).and_then(|pane| {
            self.stage.borrow_mut().panes.insert(ViewportId::ROOT, pane);
            make(&eframe::CreationContext::_new_kittest(self.ctx.clone())).map_err(|e| e.to_string())
        });
        match first {
            Ok(app) => { self.app = Some(app); self.turn(events); }
            Err(e) => { self.failed = Some(format!("{}: {e}", self.title)); self.stop(events); }
        }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, again: Again) {
        // One that was asked for before the last turn has been answered by it.
        let now = self.ctx.cumulative_pass_nr_for(again.of);
        if now == again.pass || now == again.pass + 1 { self.ask(again.at); }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, window: WindowId, event: WindowEvent) {
        let mut at_once = false;
        {
            let mut s = self.stage.borrow_mut();
            let Some((id, pane)) = s.panes.iter_mut().find(|(_, p)| p.window.id() == window) else { return };
            match &event {
                WindowEvent::RedrawRequested => {
                    // Windows wants the picture again, nothing in it is new.
                    if !pane.clear { if let Some((_, _, at)) = &pane.last { pane.show(*at); } }
                    return;
                }
                WindowEvent::CloseRequested => { pane.info.events.push(egui::ViewportEvent::Close); let (id, parent) = (*id, pane.parent); self.ctx.request_repaint_of(id); self.ctx.request_repaint_of(parent); }
                // While the person pulls at its edge Windows waits for the picture of each size.
                WindowEvent::Resized(size) => at_once = !pane.clear && pane.shown && size.width > 0 && size.height > 0,
                _ => {}
            }
            if pane.state.on_window_event(&pane.window, &event).repaint { drop(s); self.ask(Instant::now()); }
        }
        if at_once && EVENTS.with(Cell::get).is_none() { self.turn(events); }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(due) = self.due else { events.set_control_flow(ControlFlow::Wait); return };
        let at = self.drawn.map_or(due, |d| due.max(d + PACE));
        if at <= Instant::now() { self.turn(events); }
        match self.due {
            None => events.set_control_flow(ControlFlow::Wait),
            Some(due) => events.set_control_flow(ControlFlow::WaitUntil(self.drawn.map_or(due, |d| due.max(d + PACE)))),
        }
    }
}

pub(super) fn run(title: &'static str, builder: ViewportBuilder, make: eframe::AppCreator<'static>) -> Result<(), String> {
    let events = EventLoop::<Again>::with_user_event().build().map_err(|e| e.to_string())?;
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(false);
    let (send, born, stage) = (events.create_proxy(), Instant::now(), Shared::default());
    ctx.set_request_repaint_callback(move |i| {
        let _ = send.send_event(Again { of: i.viewport_id, at: Instant::now().checked_add(i.delay).unwrap_or_else(|| Instant::now() + Duration::from_secs(3600)), pass: i.current_cumulative_pass_nr });
    });
    let inside = Rc::downgrade(&stage);
    egui::Context::set_immediate_viewport_renderer(move |ctx, view| if let Some(stage) = inside.upgrade() { inner(ctx, &stage, born, view); });
    let mut run = Run { title, builder: Some(builder), make: Some(make), app: None, frame: eframe::Frame::_new_kittest(), ctx, stage, born, due: None, drawn: None, failed: None };
    events.run_app(&mut run).map_err(|e| e.to_string())?;
    run.failed.map_or(Ok(()), Err)
}
