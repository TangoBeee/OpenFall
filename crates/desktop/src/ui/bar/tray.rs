//! The small bird beside the clock. The island is no app of its own in the taskbar, so this is where it can always be found.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tray { Show, Settings, Quit }
const ITEMS: [(&str, Tray); 3] = [("Open Openfall", Tray::Show), ("Settings and activity…", Tray::Settings), ("Quit Openfall", Tray::Quit)];

/// Tells the bar. None once the bar is gone.
struct Bell { send: mpsc::Sender<Event>, ctx: egui::Context }
impl Bell { fn tell(&self, what: Tray) { if self.send.send(Event::Tray(what)).is_ok() { self.ctx.request_repaint(); } } }

pub(super) fn start(send: mpsc::Sender<Event>, ctx: egui::Context) {
    let tell = Bell { send, ctx };
    std::thread::spawn(move || { let _ = sits(tell); });
}

#[cfg(windows)]
fn sits(tell: Bell) -> Option<()> {
    use std::cell::{Cell, RefCell};
    use windows::{core::{w, PCWSTR}, Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        UI::{Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW}, WindowsAndMessaging::*},
    }};
    const CALL: u32 = WM_APP + 1;
    thread_local! {
        static TELL: RefCell<Option<Bell>> = const { RefCell::new(None) };
        static AGAIN: Cell<u32> = const { Cell::new(0) };
    }
    fn icon(window: HWND) -> NOTIFYICONDATAW {
        let png = include_bytes!("icon.png");
        let mut data = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: CALL, ..Default::default() };
        unsafe {
            let side = GetSystemMetrics(SM_CXSMICON).max(16);
            data.hIcon = CreateIconFromResourceEx(png, true, 0x0003_0000, side, side, LR_DEFAULTCOLOR).unwrap_or_default();
        }
        for (to, c) in data.szTip.iter_mut().zip("Openfall".encode_utf16()) { *to = c; }
        data
    }
    unsafe extern "system" fn hears(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let tell = |what| TELL.with_borrow(|t| if let Some(t) = t { t.tell(what) });
        if msg == AGAIN.get() { unsafe { let _ = Shell_NotifyIconW(NIM_ADD, &icon(window)); } }
        match (msg, l.0 as u32) {
            (CALL, WM_LBUTTONUP) => tell(Tray::Show),
            (CALL, WM_RBUTTONUP | WM_CONTEXTMENU) => unsafe {
                let Ok(menu) = CreatePopupMenu() else { return LRESULT(0) };
                for (i, (name, _)) in ITEMS.iter().enumerate() {
                    if i == 2 { let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()); }
                    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
                    let _ = AppendMenuW(menu, MF_STRING, i + 1, PCWSTR(name.as_ptr()));
                }
                let mut at = POINT::default();
                let _ = GetCursorPos(&mut at);
                // Without this it stays open when the person clicks elsewhere.
                let _ = SetForegroundWindow(window);
                let got = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, at.x, at.y, None, window, None).0;
                let _ = DestroyMenu(menu);
                if let Some((_, what)) = ITEMS.get((got - 1).max(-1) as usize) { tell(*what); }
            },
            (WM_DESTROY, _) => unsafe { let _ = Shell_NotifyIconW(NIM_DELETE, &icon(window)); PostQuitMessage(0); },
            _ => return unsafe { DefWindowProcW(window, msg, w, l) },
        }
        LRESULT(0)
    }
    TELL.set(Some(tell));
    unsafe {
        // Explorer forgets its icons when it starts again, and says so.
        AGAIN.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let class = WNDCLASSW { lpfnWndProc: Some(hears), lpszClassName: w!("OpenfallTray"), ..Default::default() };
        RegisterClassW(&class);
        let window = CreateWindowExW(WS_EX_TOOLWINDOW, w!("OpenfallTray"), w!("Openfall tray"), WS_POPUP, 0, 0, 0, 0, None, None, None, None).ok()?;
        WINDOW.store(window.0 as isize, std::sync::atomic::Ordering::SeqCst);
        let _ = Shell_NotifyIconW(NIM_ADD, &icon(window));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 { let _ = TranslateMessage(&msg); DispatchMessageW(&msg); }
    }
    Some(())
}
#[cfg(windows)]
static WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Left alone, the picture would stay beside the clock until the mouse comes by.
pub(super) fn gone() {
    #[cfg(windows)]
    {
        use windows::Win32::{Foundation::{HWND, LPARAM, WPARAM}, UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_CLOSE}};
        let window = WINDOW.swap(0, std::sync::atomic::Ordering::SeqCst);
        if window != 0 { unsafe { SendMessageTimeoutW(HWND(window as *mut _), WM_CLOSE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 300, None); } }
    }
}

#[cfg(target_os = "linux")]
fn sits(tell: Bell) -> Option<()> {
    use std::{collections::HashMap, sync::{Arc, Mutex}};
    use zbus::{interface, zvariant::{OwnedValue, Value}};
    type Props = HashMap<String, OwnedValue>;
    type Entry = (i32, Props, Vec<OwnedValue>);
    fn owned<'a>(v: impl Into<Value<'a>>) -> OwnedValue { v.into().try_to_owned().unwrap_or_else(|_| OwnedValue::from(false)) }
    fn props(id: i32) -> Props {
        match id {
            0 => [("children-display".to_owned(), owned("submenu"))].into(),
            9 => [("type".to_owned(), owned("separator"))].into(),
            n => ITEMS.get(n as usize - 1).map(|(name, _)| [("label".to_owned(), owned(*name))].into()).unwrap_or_default(),
        }
    }
    const ORDER: [i32; 4] = [1, 2, 9, 3];
    let tell = Arc::new(Mutex::new(tell));
    struct Item(Arc<Mutex<Bell>>, Vec<(i32, i32, Vec<u8>)>);
    #[interface(name = "org.kde.StatusNotifierItem")]
    impl Item {
        #[zbus(property)] fn category(&self) -> &str { "ApplicationStatus" }
        #[zbus(property)] fn id(&self) -> &str { "openfall" }
        #[zbus(property)] fn title(&self) -> &str { "Openfall" }
        #[zbus(property)] fn status(&self) -> &str { "Active" }
        #[zbus(property)] fn icon_name(&self) -> &str { "" }
        #[zbus(property)] fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> { self.1.clone() }
        #[zbus(property)] fn item_is_menu(&self) -> bool { false }
        #[zbus(property)] fn menu(&self) -> zbus::zvariant::OwnedObjectPath { zbus::zvariant::ObjectPath::from_static_str_unchecked("/MenuBar").into() }
        fn activate(&self, _x: i32, _y: i32) { if let Ok(t) = self.0.lock() { t.tell(Tray::Show); } }
        fn secondary_activate(&self, _x: i32, _y: i32) {}
        fn context_menu(&self, _x: i32, _y: i32) {}
    }
    struct Menu(Arc<Mutex<Bell>>);
    #[interface(name = "com.canonical.dbusmenu")]
    impl Menu {
        #[zbus(property)] fn version(&self) -> u32 { 3 }
        #[zbus(property)] fn status(&self) -> &str { "normal" }
        #[zbus(property)] fn text_direction(&self) -> &str { "ltr" }
        #[zbus(property)] fn icon_theme_path(&self) -> Vec<String> { vec![] }
        fn get_layout(&self, parent: i32, _depth: i32, _names: Vec<String>) -> (u32, Entry) {
            let inner = if parent == 0 { ORDER.iter().map(|id| owned(Value::from((*id, props(*id), Vec::<OwnedValue>::new())))).collect() } else { vec![] };
            (1, (parent, props(parent), inner))
        }
        fn get_group_properties(&self, ids: Vec<i32>, _names: Vec<String>) -> Vec<(i32, Props)> {
            (if ids.is_empty() { ORDER.to_vec() } else { ids }).into_iter().map(|id| (id, props(id))).collect()
        }
        fn get_property(&self, id: i32, name: String) -> OwnedValue { props(id).remove(&name).unwrap_or_else(|| owned("")) }
        fn event(&self, id: i32, what: String, _data: OwnedValue, _time: u32) {
            if what != "clicked" { return; }
            if let (Some((_, t)), Ok(tell)) = (ITEMS.get((id - 1).max(0) as usize), self.0.lock()) { tell.tell(*t); }
        }
        fn about_to_show(&self, _id: i32) -> bool { false }
    }
    let png = eframe::icon_data::from_png_bytes(include_bytes!("icon.png")).ok()?;
    let (w, h) = (png.width as usize, png.height as usize);
    // Small enough to send, and sharp where it is shown.
    let side = 48.min(w);
    let dots: Vec<u8> = (0..side * side).flat_map(|i| {
        let (x0, y0) = (i % side * w / side, i / side * h / side);
        let (x1, y1) = (((i % side + 1) * w / side).max(x0 + 1), ((i / side + 1) * h / side).max(y0 + 1));
        let mut sum = [0u32; 4];
        for y in y0..y1 { for x in x0..x1 { let p = &png.rgba[(y * w + x) * 4..][..4]; let a = p[3] as u32; for c in 0..3 { sum[c] += p[c] as u32 * a; } sum[3] += a; } }
        let (a, n) = (sum[3].max(1), ((x1 - x0) * (y1 - y0)) as u32);
        [(sum[3] / n) as u8, (sum[0] / a) as u8, (sum[1] / a) as u8, (sum[2] / a) as u8]
    }).collect();
    let name = format!("org.kde.StatusNotifierItem-{}-1", std::process::id());
    let bus = zbus::blocking::connection::Builder::session().ok()?
        .name(name.as_str()).ok()?
        .serve_at("/StatusNotifierItem", Item(tell.clone(), vec![(side as i32, side as i32, dots)])).ok()?
        .serve_at("/MenuBar", Menu(tell)).ok()?
        .build().ok()?;
    // The desktop may still be starting. One without such a place never answers, and then there is none.
    for wait in [1, 4, 15, 40] {
        if bus.call_method(Some("org.kde.StatusNotifierWatcher"), "/StatusNotifierWatcher", Some("org.kde.StatusNotifierWatcher"), "RegisterStatusNotifierItem", &name.as_str()).is_ok() {
            loop { std::thread::park(); }
        }
        std::thread::sleep(Duration::from_secs(wait));
    }
    None
}
