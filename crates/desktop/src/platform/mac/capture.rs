use super::*;

/// Run a helper tool quietly; true when it succeeded.
pub(super) fn quiet(tool: &str, args: &[&str]) -> bool {
    Command::new(tool)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
/// A PNG to a change-check thumbnail and, with `full`, a JPEG of at most
/// 1280 pixels for the model. The two conversions run in parallel.
pub(super) fn convert(png: &std::path::Path, full: bool) -> Result<(Thumb, Option<Vec<u8>>)> {
    let (bmp, jpg) = (png.with_extension("bmp"), png.with_extension("jpg"));
    let _cleanup = Scratch(vec![bmp.clone(), jpg.clone()]);
    let p = |x: &std::path::Path| x.to_string_lossy().into_owned();
    let jpeg_job = full.then(|| {
        Command::new("/usr/bin/sips")
            .args(["-s", "format", "jpeg", "-s", "formatOptions", "70", "-Z", "1280", &p(png), "--out", &p(&jpg)])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
    });
    let thumb_ok = quiet("/usr/bin/sips", &["-s", "format", "bmp", "-Z", "400", &p(png), "--out", &p(&bmp)]);
    let thumb = thumb_ok.then(|| std::fs::read(&bmp).ok()).flatten().and_then(|b| Thumb::from_bmp(&b)).ok_or("Could not read the screenshot.")?;
    let jpeg = match jpeg_job {
        Some(job) => {
            let ok = job.and_then(|mut c| c.wait()).is_ok_and(|s| s.success());
            Some(ok.then(|| std::fs::read(&jpg).ok()).flatten().ok_or("Could not convert the screenshot.")?)
        }
        None => None,
    };
    Ok((thumb, jpeg))
}
pub(super) fn masked_capture(png: &std::path::Path, rect: [f64; 4], fields: &[[f64; 4]]) -> Result<Shot> {
    masked_rgb(png, rect, fields)?.shot(rect, true)
}
pub(super) fn masked_rgb(png: &std::path::Path, rect: [f64; 4], fields: &[[f64; 4]]) -> Result<Rgb> {
    let bmp = png.with_extension("bmp");
    let _cleanup = Scratch(vec![bmp.clone()]);
    let ok = quiet("/usr/bin/sips", &["-s", "format", "bmp", &png.to_string_lossy(), "--out", &bmp.to_string_lossy()]);
    let mut img = ok.then(|| std::fs::read(&bmp).ok()).flatten().and_then(|b| Rgb::from_bmp(&b)).ok_or("Could not read the screenshot.")?;
    mask(&mut img, rect, fields);
    Ok(img)
}

type ListImage = unsafe extern "C" fn(CGRect, u32, u32, u32) -> *mut c_void;
/// The window's pixels straight from the window server, about a hundred times faster than
/// the screencapture tool. Looked up at run time: where a macOS version drops it, the tool
/// takes over. `sharp` keeps full Retina resolution; otherwise one pixel per point.
pub(super) fn window_pixels(number: u32, sharp: bool) -> Option<Rgb> { window_part(number, sharp, [0., 0., 1., 1.], usize::MAX) }

/// The same for a part of the window, given in fractions of it, with a longer side of at most `most`
/// pixels. The system scales it, which takes a tenth of the time it would take here.
pub(super) fn window_part(number: u32, sharp: bool, [px, py, pw, ph]: [f64; 4], most: usize) -> Option<Rgb> {
    static FIND: std::sync::OnceLock<Option<ListImage>> = std::sync::OnceLock::new();
    let grab = (*FIND.get_or_init(|| unsafe {
        let f = dlsym(-2isize as *mut c_void, c"CGWindowListCreateImage".as_ptr());
        (!f.is_null()).then(|| std::mem::transmute::<*mut c_void, ListImage>(f))
    }))?;
    unsafe {
        // Only this window (1 << 3), without its shadow (1), at nominal resolution (1 << 4).
        let image = grab(CGRect { origin: CGPoint { x: f64::INFINITY, y: f64::INFINITY }, size: CGSize { width: 0., height: 0. } },
            1 << 3, number, if sharp { 1 } else { 1 | 1 << 4 });
        if image.is_null() { return None; }
        let (iw, ih) = (CGImageGetWidth(image), CGImageGetHeight(image));
        let mut out = None;
        if (2..=16384).contains(&iw) && (2..=16384).contains(&ih) && iw * ih <= 64 << 20 {
            let (pw, ph) = (iw as f64 * pw, ih as f64 * ph);
            let scale = (most as f64 / pw.max(ph)).min(1.);
            let (w, h) = (((pw * scale).round() as usize).max(2), ((ph * scale).round() as usize).max(2));
            let mut data = vec![0u8; w * h * 4];
            let space = CGColorSpaceCreateDeviceRGB();
            // 5: red, green, blue, unused.
            let ctx = CGBitmapContextCreate(data.as_mut_ptr().cast(), w, h, 8, w * 4, space, 5);
            CFRelease(space);
            if !ctx.is_null() {
                if scale < 1. { CGContextSetInterpolationQuality(ctx, 2); }
                // Its rows are counted from below.
                let (dw, dh) = (iw as f64 * scale, ih as f64 * scale);
                CGContextDrawImage(ctx, CGRect { origin: CGPoint { x: -px * dw, y: h as f64 - dh + py * dh }, size: CGSize { width: dw, height: dh } }, image);
                CFRelease(ctx);
                let px = data.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                out = Some(Rgb { w, h, px });
            }
        }
        CFRelease(image);
        out
    }
}

/// Temporary files of one capture, removed when dropped.
pub(super) struct Scratch(Vec<std::path::PathBuf>);
impl Drop for Scratch {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}
/// Openfall itself and the processes hosting it (a terminal running Claude Code, an IDE).
pub(super) fn excluded() -> Vec<i32> {
    let mut pids = vec![std::process::id() as i32];
    let mut pid = std::process::id() as i32;
    for _ in 0..10 {
        let Ok(out) = Command::new("/bin/ps").args(["-o", "ppid=", "-p", &pid.to_string()]).output() else { break };
        match String::from_utf8_lossy(&out.stdout).trim().parse::<i32>() {
            Ok(p) if p > 1 => {
                pids.push(p);
                pid = p
            }
            _ => break,
        }
    }
    pids
}
impl Native {
    /// The window's pixels without a helper program; None where the system no longer offers it.
    pub(super) fn capture_direct(&mut self, sharp: bool) -> Result<Option<(Rgb, Win)>> {
        self.allowed_to_capture()?;
        let win = self.still_window().ok_or("The app has no window on screen")?;
        let Some(img) = window_pixels(win.number, sharp) else { return Ok(None) };
        self.confirm_identity()?;
        if self.front_window().map(|w| (w.number, w.rect)) != Some((win.number, win.rect)) {
            return Err("The window moved during capture".into());
        }
        Ok(Some((img, win)))
    }
    pub(super) fn allowed_to_capture(&mut self) -> Result<()> {
        self.confirm_identity()?;
        if !unsafe { CGPreflightScreenCaptureAccess() } {
            // The system's own prompt, once per run; the person decides in System Settings.
            static ASKED: std::sync::Once = std::sync::Once::new();
            ASKED.call_once(|| unsafe {
                CGRequestScreenCaptureAccess();
            });
            return Err("Screen Recording is off for the app that launched Openfall. Allow it in System Settings → Privacy & Security → Screen Recording, then restart it.".into());
        }
        Ok(())
    }
    pub(super) fn capture_file(&mut self) -> Result<(Scratch, std::path::PathBuf, Win)> {
        self.allowed_to_capture()?;
        let win = self.still_window().ok_or("The app has no window on screen")?;
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("openfall-{}-{n}", std::process::id()));
        let png = base.with_extension("png");
        let _cleanup = Scratch(vec![png.clone()]);
        if !quiet("/usr/sbin/screencapture", &["-x", "-o", &format!("-l{}", win.number), "-t", "png", &png.to_string_lossy()]) {
            return Err("The screenshot failed.".into());
        }
        self.confirm_identity()?;
        if self.front_window().map(|w| (w.number, w.rect)) != Some((win.number, win.rect)) {
            return Err("The window moved during capture".into());
        }
        Ok((_cleanup, png, win))
    }
}

/// Run manually with a non-private, continuously changing front window on macOS 14+.
#[test]
#[ignore = "times live capture of the front window"]
fn time_window_pixels_and_warm_stream() {
    let pid = frontmost().unwrap();
    let number = window_list().into_iter().find(|w| w.pid == pid && w.layer == 0).unwrap().number;
    let frame = window_pixels(number, false).expect("window capture unavailable");
    let mut times = Vec::new();
    for _ in 0..30 {
        let start = Instant::now();
        let next = window_pixels(number, false).unwrap();
        times.push(start.elapsed().as_micros());
        assert_eq!((frame.w, frame.h), (next.w, next.h));
    }
    times.sort_unstable();
    eprintln!("window_pixels median {} us, p90 {} us", times[15], times[26]);
    assert!(Command::new("swift").args(["-O", "tests/warm.swift"])
        .args([number.to_string(), frame.w.to_string(), frame.h.to_string()]).status().unwrap().success());
}
