use super::*;
use windows_capture::{
    capture::{Context, GraphicsCaptureApiHandler},
    encoder::*,
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    monitor::Monitor,
    settings::*,
    window::Window,
};

struct Picture {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    at: Instant,
}
struct Frames {
    output: mpsc::SyncSender<Picture>,
    last: Option<Instant>,
}

impl GraphicsCaptureApiHandler for Frames {
    type Flags = mpsc::SyncSender<Picture>;
    type Error = String;
    fn new(ctx: Context<Self::Flags>) -> Result<Self, String> {
        Ok(Self { output: ctx.flags, last: None })
    }
    fn on_frame_arrived(&mut self, frame: &mut Frame, _: InternalCaptureControl) -> Result<(), String> {
        if self.last.is_some_and(|t| t.elapsed() < Duration::from_millis(39)) {
            return Ok(());
        }
        let at = Instant::now();
        self.last = Some(at);
        let (width, height) = (frame.width(), frame.height());
        if width < 2 || height < 2 {
            return Ok(());
        }
        let buffer = frame.buffer().map_err(|e| e.to_string())?;
        let mut scratch = Vec::new();
        let pixels = buffer.as_nopadding_buffer(&mut scratch).to_vec();
        let _ = self.output.try_send(Picture { width, height, pixels, at });
        Ok(())
    }
}

fn settings<T: TryInto<GraphicsCaptureItemType>>(
    item: T,
    tx: mpsc::SyncSender<Picture>,
) -> Settings<mpsc::SyncSender<Picture>, T> {
    Settings::new(
        item,
        CursorCaptureSettings::WithCursor,
        DrawBorderSettings::Default,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        tx,
    )
}

// Keep the encoder's original dimensions across resizes.
fn fit(pic: &Picture, width: u32, height: u32, out: &mut [u8]) {
    let stride = width as usize * 4;
    let source = pic.width as usize * 4;
    debug_assert_eq!(out.len(), stride * height as usize);
    if pic.width != width || pic.height != height {
        out.fill(0);
    }
    // The encoder takes bottom-up BGRA. Work from the top of the image.
    let rows = out.chunks_exact_mut(stride).rev();
    if pic.width <= width && pic.height <= height {
        for (dst, src) in rows.zip(pic.pixels.chunks_exact(source)) {
            dst[..source].copy_from_slice(src);
        }
        return;
    }
    let scale = (f64::from(width) / f64::from(pic.width)).min(f64::from(height) / f64::from(pic.height));
    let fitted_width = (f64::from(pic.width) * scale).round().max(1.) as usize;
    let fitted_height = (f64::from(pic.height) * scale).round().max(1.) as usize;
    for (y, dst) in rows.take(fitted_height).enumerate() {
        let start = y * pic.height as usize / fitted_height * source;
        let src = &pic.pixels[start..start + source];
        for (x, pixel) in dst.chunks_exact_mut(4).take(fitted_width).enumerate() {
            let offset = x * pic.width as usize / fitted_width * 4;
            pixel.copy_from_slice(&src[offset..offset + 4]);
        }
    }
}

fn front_window() -> Option<Window> {
    let eligible = |w: &Window| w.process_id().is_ok_and(|pid| pid != std::process::id()) && w.is_valid();
    Window::foreground()
        .ok()
        .filter(eligible)
        .or_else(|| Window::enumerate().ok()?.into_iter().find(eligible))
}

fn front_monitor() -> Result<Monitor, String> {
    use ::windows::Win32::{
        Foundation::HWND,
        Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST},
    };
    let primary = Monitor::primary().map_err(|e| e.to_string())?;
    let wanted = front_window().map(|w| {
        let h = unsafe { MonitorFromWindow(HWND(w.as_raw_hwnd()), MONITOR_DEFAULTTONEAREST) };
        h.0 as isize
    });
    let monitors = Monitor::enumerate()
        .unwrap_or_default()
        .into_iter()
        .map(|m| (m.as_raw_hmonitor() as isize, m))
        .collect();
    Ok(crate::platform::pick_monitor(wanted, monitors, primary))
}

pub(super) fn capture(req: Request) -> Result<PathBuf, String> {
    use ::windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
    struct RoGuard;
    impl Drop for RoGuard {
        fn drop(&mut self) { unsafe { RoUninitialize() }; }
    }
    let _ro = RoGuard;
    let mut privacy = crate::platform::RecordingPrivacy::default();
    let target = if req.window {
        Some(front_window().ok_or("No window to record.")?)
    } else {
        None
    };
    let hwnd = target.map(|w| w.as_raw_hwnd() as isize);
    let mut rules = crate::keep_out::current();
    let initially_allowed = privacy.allowed(hwnd, &rules);
    if !initially_allowed && req.window {
        return Err("Window is private.".into());
    }
    let (tx, rx) = mpsc::sync_channel(1);
    let control = match target {
        Some(w) => Frames::start_free_threaded(settings(w, tx)),
        None => Frames::start_free_threaded(settings(front_monitor()?, tx)),
    }
    .map_err(|e| e.to_string())?;
    let result = (|| {
        let waiting = Instant::now();
        let first = loop {
            if req.stopped() {
                return Err("Stopped.".into());
            }
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(frame) => break frame,
                Err(mpsc::RecvTimeoutError::Timeout) if waiting.elapsed() < Duration::from_secs(8) => continue,
                Err(_) => return Err("No picture received.".into()),
            }
        };
        let (width, height) = (first.width & !1, first.height & !1);
        let (audio_tx, audio) = mpsc::sync_channel::<Vec<i16>>(64);
        #[cfg(feature = "mic")]
        let _mic = if req.microphone {
            Some(crate::voice::mic::capture(48000, move |samples| {
                !matches!(audio_tx.try_send(samples), Err(mpsc::TrySendError::Disconnected(_)))
            })?)
        } else {
            None
        };
        #[cfg(not(feature = "mic"))]
        {
            drop(audio_tx);
            if req.microphone {
                return Err("Microphone support is unavailable.".into());
            }
        }
        let (path, file) = reserve("mp4")?;
        drop(file);
        let reserved = Reserved::new(path.clone());
        let mut encoder = VideoEncoder::new(
            VideoSettingsBuilder::new(width, height).frame_rate(24).bitrate(8_000_000).sub_type(VideoSettingsSubType::H264),
            AudioSettingsBuilder::new().sample_rate(48000).channel_count(1).bitrate(96_000).disabled(!req.microphone),
            ContainerSettingsBuilder::new().sub_type(ContainerSettingsSubType::MPEG4),
            &path,
        )
        .map_err(|e| e.to_string())?;
        let mut last = vec![0; width as usize * height as usize * 4];
        let mut picture = Some(first);
        let start = Instant::now();
        let mut checked = start;
        let mut held = false;
        let mut resume = None;
        let mut audio_samples = 0i64;
        let mut warned = false;
        let mut sent = false;
        let mut last_sent = start;
        let mut reason = None;
        while !req.stopped() && start.elapsed() < req.seconds {
            if checked.elapsed() >= Duration::from_millis(250) {
                rules = crate::keep_out::current();
                checked = Instant::now();
                if path.metadata().is_ok_and(|m| m.len() >= 980_000_000) {
                    break;
                }
            }
            if picture.is_none() {
                picture = rx.recv_timeout(Duration::from_millis(42)).ok();
            }
            if req.stopped() || start.elapsed() >= req.seconds {
                break;
            }
            if control.is_finished() {
                reason = Some("Window closed.");
                break;
            }
            let allowed = privacy.allowed(hwnd, &rules) && (initially_allowed || sent);
            if !allowed {
                if req.window {
                    reason = Some("Window is private.");
                    break;
                }
                held = true;
            } else if held {
                // Even a queued frame could still show the private window.
                resume = Some(Instant::now());
                held = false;
            }
            if let Some(pic) = picture.take().filter(|p| allowed && resume.is_none_or(|t| p.at > t)) {
                fit(&pic, width, height, &mut last);
            } else if sent && last_sent.elapsed() < Duration::from_millis(250) {
                for samples in audio.try_iter() {
                    send_audio(&mut encoder, samples, &mut audio_samples)?;
                }
                continue;
            }
            let ticks = (start.elapsed().as_nanos() / 100) as i64;
            encoder.send_frame_buffer(&last, ticks).map_err(|e| e.to_string())?;
            last_sent = Instant::now();
            if !sent {
                req.started();
                sent = true;
            }
            if held && !warned {
                req.notice("Picture held while a private window is visible.");
                warned = true;
            }
            for samples in audio.try_iter() {
                send_audio(&mut encoder, samples, &mut audio_samples)?;
            }
        }
        encoder.finish().map_err(|e| e.to_string())?;
        if !sent || path.metadata().map_or(true, |m| m.len() == 0 || m.len() > LIMIT) {
            return Err(reason.unwrap_or("No video was saved.").into());
        }
        if let Some(reason) = reason {
            req.notice(reason);
        }
        Ok(reserved.keep())
    })();
    let _ = control.stop();
    result
}

fn send_audio(encoder: &mut VideoEncoder, samples: Vec<i16>, count: &mut i64) -> Result<(), String> {
    if samples.is_empty() {
        return Ok(());
    }
    let ticks = *count * 10_000_000 / 48_000;
    *count += samples.len() as i64;
    let bytes: Vec<u8> = samples.into_iter().flat_map(i16::to_le_bytes).collect();
    encoder.send_audio_buffer(&bytes, ticks).map_err(|e| e.to_string())
}

#[test]
fn recording_packs_top_aligned_rows_bottom_up() {
    let pic = Picture { width: 1, height: 2, pixels: (1..=8).collect(), at: Instant::now() };
    let mut out = [255; 24];
    fit(&pic, 2, 3, &mut out);
    assert_eq!(out, [0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0, 1, 2, 3, 4, 0, 0, 0, 0]);
    fit(&pic, 1, 2, &mut out[..8]);
    assert_eq!(out[..8], [5, 6, 7, 8, 1, 2, 3, 4]);
}

#[test]
fn recording_scales_oversize_pictures_to_fit() {
    let pic = Picture { width: 4, height: 2, pixels: (1..=32).collect(), at: Instant::now() };
    let mut out = [255; 16];
    fit(&pic, 2, 2, &mut out);
    assert_eq!(out, [0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 9, 10, 11, 12]);

    let pic = Picture { width: 2, height: 4, ..pic };
    fit(&pic, 2, 2, &mut out);
    assert_eq!(out, [17, 18, 19, 20, 0, 0, 0, 0, 1, 2, 3, 4, 0, 0, 0, 0]);
}
