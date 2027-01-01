//! Local recognition on the already masked, reduced screenshot.
use crate::capture::shot::{jpeg_size, Shot};
type Label = (String, [f64; 4]);

/// Rectangles are in global screen coordinates. Missing OCR support yields no labels.
#[allow(dead_code)]
pub fn read_text(shot: &Shot) -> Vec<Label> {
    let (w, h) = shot.size;
    if w == 0 || h == 0 || w.max(h) > 4096 || shot.jpeg.len() > 8 << 20 || jpeg_size(&shot.jpeg) != Some(shot.size) {
        return vec![];
    }
    recognize(shot, false).unwrap_or_default().into_iter().filter_map(|label| map(shot, label)).take(512).collect()
}

/// The lines of a picture, and what the reader of lines skips: lone digits and letters. In its own pixels.
#[allow(dead_code)]
pub fn read_marks(img: &crate::capture::shot::Rgb) -> Vec<Label> {
    let of = |img: &crate::capture::shot::Rgb, quick: bool| -> Vec<Label> {
        let Ok(shot) = img.clone().shot([0., 0., img.w as f64, img.h as f64], true) else { return vec![] };
        if shot.jpeg.len() > 8 << 20 { return vec![]; }
        recognize(&shot, quick).unwrap_or_default().into_iter().filter_map(|label| map(&shot, label)).take(512).collect()
    };
    let mut all = of(img, false);
    // A number by itself has no full stop: that is a speck.
    for (text, _) in &mut all { let n = text.trim_end_matches(['.', ',', '\'', '·', '•']); if !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()) { text.truncate(n.len()); } }
    // Right if it is all of the mark, and no edge of a box was taken for a bracket.
    let meets = |l: &Label, m: &[usize; 4]| { let ([x, y, w, h], m) = (l.1, m.map(|v| v as f64)); x < m[0] + m[2] && m[0] < x + w && y < m[1] + m[3] && m[1] < y + h };
    let right = |l: &Label, m: &[usize; 4]| {
        let ([x, _, w, _], m) = (l.1, m.map(|v| v as f64));
        let covers = (x + w).min(m[0] + m[2]) - x.max(m[0]) >= m[2] * 0.7;
        covers && (l.0.chars().count() > 4 || l.0.chars().all(|c| c.is_alphanumeric() || c == ' '))
    };
    let mut left = crate::capture::marks::marks(img);
    // A nought by itself is narrow, the letter is as wide as it is tall.
    let noughts: Vec<[usize; 4]> = left.iter().filter(|m| m[2] * 4 < m[3] * 3).copied().collect();
    // One short word over two marks that stand apart is neither of them.
    let two: Vec<bool> = all.iter().map(|l| l.0.chars().count() <= 4 && left.iter().filter(|m| meets(l, m)).count() > 1).collect();
    let right = |l: &Label, m: &[usize; 4]| right(l, m) && !all.iter().position(|o| o == l).is_some_and(|i| two[i]);
    left.retain(|m| !all.iter().any(|l| meets(l, m) && right(l, m)));
    let of = &of;
    let more: Vec<Label> = std::thread::scope(|scope| left.chunks(left.len().div_ceil(4).max(1)).map(|some| scope.spawn(move || some.iter().filter_map(|spot| {
        let one = crate::capture::marks::alone(img, *spot);
        [true, false].into_iter().find_map(|quick| {
            let text: String = of(&one, quick).into_iter().map(|l| l.0).collect();
            let text = text.trim();
            (!text.is_empty() && text.chars().count() <= 3 && text.chars().all(char::is_alphanumeric)).then(|| (text.to_string(), spot.map(|v| v as f64)))
        })
    }).collect::<Vec<_>>())).collect::<Vec<_>>().into_iter().flat_map(|t| t.join().unwrap_or_default()).collect());
    all.retain(|l| l.0.chars().count() > 4 || !more.iter().any(|m| meets(l, &m.1.map(|v| v as usize))));
    all.extend(more);
    for l in &mut all { if matches!(l.0.as_str(), "o" | "O") && noughts.iter().any(|m| meets(l, m)) { l.0 = "0".into(); } }
    all
}

/// Never guess between duplicate labels or accept a partial match.
#[allow(dead_code)]
pub fn unique_label(labels: &[Label], name: &str) -> Option<[f64; 4]> {
    let name = name.trim();
    let mut matches = labels.iter().filter(|(text, _)| text == name && !name.is_empty());
    let rect = matches.next()?.1;
    matches.next().is_none().then_some(rect)
}

/// Load the recognizer ahead of time: the first use in a process takes about 0.3 s.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn warm() {
    let blank = crate::capture::shot::Rgb { w: 64, h: 64, px: vec![255; 64 * 64 * 3] };
    if let Ok(shot) = blank.shot([0., 0., 64., 64.], true) { read_text(&shot); }
}

fn map(shot: &Shot, (text, [x, y, w, h]): Label) -> Option<Label> {
    let (iw, ih) = (shot.size.0 as f64, shot.size.1 as f64);
    let [left, top, width, height] = shot.rect;
    let text = text.trim();
    if text.is_empty() || !shot.rect.iter().all(|n| n.is_finite())
        || !(width > 0. && height > 0. && x >= 0. && y >= 0. && w > 0. && h > 0. && x+w <= iw && y+h <= ih) {
        return None;
    }
    let (sx, sy) = (width / iw, height / ih);
    Some((text.into(), [left+x*sx, top+y*sy, w*sx, h*sy]))
}

#[cfg(target_os = "macos")]
fn recognize(shot: &Shot, quick: bool) -> Option<Vec<Label>> {
    use objc2::{class, msg_send, rc::{autoreleasepool, Allocated, Retained}, runtime::{AnyClass, AnyObject}};
    use objc2_foundation::{NSArray, NSData, NSPoint, NSRect, NSString};
    #[link(name = "Vision", kind = "framework")]
    extern "C" {}
    autoreleasepool(|_| unsafe {
        let request: Retained<AnyObject> = msg_send![AnyClass::get(c"VNRecognizeTextRequest")?, new];
        // Labels are not sentences: guessing dictionary words costs time and changes names.
        let () = msg_send![&*request, setUsesLanguageCorrection: false];
        let options: Retained<AnyObject> = msg_send![class!(NSDictionary), new];
        let data = NSData::with_bytes(&shot.jpeg);
        let alloc: Allocated<AnyObject> = msg_send![class!(VNImageRequestHandler), alloc];
        let handler: Retained<AnyObject> = msg_send![alloc, initWithData: &*data, options: &*options];
        if quick { let () = msg_send![&*request, setRecognitionLevel: 1isize]; }
        let requests = NSArray::from_slice(&[&*request]);
        let ok: bool = msg_send![&*handler, performRequests: &*requests, error: std::ptr::null_mut::<*mut AnyObject>()];
        if !ok { return None; }
        let (w, h) = (shot.size.0 as f64, shot.size.1 as f64);
        let results: Option<Retained<NSArray<AnyObject>>> = msg_send![&*request, results];
        let results = results?;
        let mut labels = vec![];
        for i in 0..results.len().min(512) {
            let obs = results.objectAtIndex(i);
            let candidates: Retained<NSArray<AnyObject>> = msg_send![&*obs, topCandidates: 1usize];
            if let Some(best) = candidates.firstObject() {
                let text: Retained<NSString> = msg_send![&*best, string];
                let r: NSRect = msg_send![&*obs, boundingBox];
                let (left, right): (NSPoint, NSPoint) = (msg_send![&*obs, topLeft], msg_send![&*obs, topRight]);
                let text = if left.x > right.x { upright(&text.to_string()) } else { text.to_string() };
                labels.push((text, [r.origin.x*w, (1.-r.origin.y-r.size.height)*h, r.size.width*w, r.size.height*h]));
            }
        }
        Some(labels)
    })
}

/// A number that was read upside down: 90 looks like 06 then. What else stands on its head stays as it is.
#[cfg(any(target_os = "macos", test))]
fn upright(text: &str) -> String {
    let turned: Option<String> = text.trim().chars().rev().map(|c| match c { '6' => Some('9'), '9' => Some('6'), '0' | 'o' | 'O' => Some('0'), '1' | '8' => Some(c), _ => None }).collect();
    turned.filter(|t| t.chars().any(|c| c.is_ascii_digit())).unwrap_or_else(|| text.into())
}

#[cfg(windows)]
pub(crate) fn mta() -> bool {
    use windows::Win32::System::Com::CoIncrementMTAUsage;
    // The classes used below are kept for the next picture. They live in the runtime, so it has to stay when
    // the thread that read this one ends: without that, the second picture would be read through dead pointers.
    static STAYS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *STAYS.get_or_init(|| unsafe { CoIncrementMTAUsage() }.is_ok())
}

/// Run WinRT OCR on an encoded image stream (JPEG, PNG, BMP). Caller must be on an MTA thread.
#[cfg(windows)]
pub(crate) fn recognize_stream(
    stream: &windows::Storage::Streams::InMemoryRandomAccessStream,
) -> windows::core::Result<(Vec<Label>, String)> {
    use windows::{
        Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat},
        Media::Ocr::OcrEngine,
    };
    stream.Seek(0)?;
    let bitmap = BitmapDecoder::CreateAsync(stream)?.join()?
        .GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Gray8, BitmapAlphaMode::Ignore)?.join()?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let mut labels = vec![];
    let mut lines = vec![];
    for line in result.Lines()? {
        lines.push(line.Text()?.to_string());
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            labels.push((word.Text()?.to_string(), [r.X.into(), r.Y.into(), r.Width.into(), r.Height.into()]));
        }
    }
    Ok((labels, lines.join("\n")))
}

/// Whether on-device text recognition is available here, checked once and cached.
#[cfg(windows)]
pub fn available() -> bool {
    use windows::{Media::Ocr::OcrEngine, Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED}};
    static READY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *READY.get_or_init(|| {
        if !mta() { return false; }
        std::thread::scope(|scope| scope.spawn(|| {
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() { return false; }
            let ok = OcrEngine::TryCreateFromUserProfileLanguages().is_ok();
            unsafe { RoUninitialize() };
            ok
        }).join().unwrap_or(false))
    })
}

#[cfg(windows)]
fn recognize(shot: &Shot, _quick: bool) -> Option<Vec<Label>> {
    use windows::{
        Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
        Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    };
    if !mta() { return None; }
    std::thread::scope(|scope| scope.spawn(|| {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).ok()? };
        let result = (|| -> windows::core::Result<Vec<Label>> {
            let stream = InMemoryRandomAccessStream::new()?;
            let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
            writer.WriteBytes(&shot.jpeg)?;
            writer.StoreAsync()?.join()?;
            Ok(recognize_stream(&stream)?.0)
        })();
        unsafe { RoUninitialize() };
        result.ok()
    }).join().ok().flatten())
}

#[cfg(any(target_os = "linux", test))]
fn has_executable(name: &str, path_var: &std::ffi::OsStr) -> bool {
    std::env::split_paths(path_var).any(|dir| {
        let candidate = dir.join(name);
        let Ok(meta) = std::fs::metadata(&candidate) else { return false };
        if !meta.is_file() { return false; }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            meta.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        { true }
    })
}

/// Whether `tesseract` (and `timeout`) are available on PATH, checked once and cached.
#[cfg(target_os = "linux")]
pub fn available() -> bool {
    static READY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *READY.get_or_init(|| {
        std::env::var_os("PATH").is_some_and(|p| has_executable("tesseract", &p) && has_executable("timeout", &p))
    })
}

#[cfg(target_os = "linux")]
fn recognize(shot: &Shot, _quick: bool) -> Option<Vec<Label>> {
    use std::{io::Write, process::{Command, Stdio}};
    let mut child = Command::new("timeout").args(["10", "tesseract", "stdin", "stdout", "tsv"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let sent = child.stdin.take()?.write_all(&shot.jpeg);
    let output = child.wait_with_output().ok()?;
    sent.ok()?;
    if !output.status.success() { return None; }
    Some(std::str::from_utf8(&output.stdout).ok()?.lines().filter_map(tsv).collect())
}

#[cfg(any(target_os = "linux", test))]
fn tsv(row: &str) -> Option<Label> {
    let mut cols = row.splitn(12, '\t');
    if cols.next()? != "5" { return None; }
    let x = cols.nth(5)?.parse().ok()?;
    let y = cols.next()?.parse().ok()?;
    let w = cols.next()?.parse().ok()?;
    let h = cols.next()?.parse().ok()?;
    Some((cols.nth(1)?.into(), [x,y,w,h]))
}

#[test]
fn maps_only_valid_words() {
    let shot = Shot { size: (100, 50), rect: [-500., -100., 200., 150.], ..Default::default() };
    let word = tsv("5\t1\t1\t1\t1\t1\t20\t10\t80\t15\t92\t Save ").unwrap();
    assert_eq!(map(&shot, word), Some(("Save".into(), [-460., -70., 160., 45.])));
    assert!(map(&shot, ("bad".into(), [20., 10., 81., 15.])).is_none());
    assert!(tsv("5\t1").is_none());
    assert!(read_text(&shot).is_empty());
}

#[test]
fn a_number_on_its_head_is_turned_back() {
    assert_eq!(["06", "99", "096", "o9", "81"].map(upright), ["90", "66", "960", "60", "18"]);
    // Words, and numbers that cannot be one the other way round.
    assert_eq!(["42", "Save", "o", ""].map(upright), ["42", "Save", "0", ""]);
}

#[test]
fn requires_one_complete_label() {
    let a = ("Save".into(), [1., 2., 3., 4.]);
    let b = ("Save as".into(), [4., 5., 6., 7.]);
    assert_eq!(unique_label(&[a.clone(), b.clone()], "Save"), Some(a.1));
    assert!(unique_label(&[b], "Save").is_none());
    assert!(unique_label(&[a.clone(), a], "Save").is_none());
}

#[test]
fn executable_lookup_requires_runnable_file() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("tesseract");
    std::fs::write(&bin, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!has_executable("tesseract", dir.path().as_os_str()));
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert!(has_executable("tesseract", dir.path().as_os_str()));
    assert!(!has_executable("missing_ocr_tool", dir.path().as_os_str()));
}

#[cfg(target_os = "android")]
fn recognize(_: &Shot, _: bool) -> Option<Vec<Label>> { None }
