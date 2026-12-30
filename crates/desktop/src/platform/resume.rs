//! Cross-platform resume discovery and text extraction for Windows and Linux.
//! Only called when a form asks for a resume.
#[cfg(not(windows))]
use crate::platform::command;
use crate::platform::files::{self, Kind, Want};
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};
#[cfg(not(windows))]
use std::process::Command;

const RESUME_EXTS: &[&str] = &["pdf", "docx", "doc", "odt", "rtf", "txt", "md"];
const MAX_ZIP_FILE: u64 = 20 * 1024 * 1024;
const MAX_ZIP_ENTRY: usize = 4 * 1024 * 1024;
const MAX_ZIP_ENTRIES: usize = 4096;

#[cfg(not(windows))]
fn run_tool(c: &mut Command, stop: &dyn Fn() -> bool) -> Option<Vec<u8>> {
    let r = command::run(c, Duration::from_secs(4), 2_000_000, stop).ok()?;
    (r.code == Some(0) && !r.out.is_empty()).then_some(r.out)
}

fn read_capped(path: &Path, max: u64) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    f.by_ref().take(max).read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn clean_lines(raw: &str) -> String {
    raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Extract plain text from OOXML (`word/document.xml`) or ODF (`content.xml`) bytes.
fn xml_text(bytes: &[u8]) -> String {
    use xml::reader::{EventReader, XmlEvent};
    let mut out = String::new();
    let parser = EventReader::new(bytes);
    for event in parser {
        match event {
            Ok(XmlEvent::Characters(s)) | Ok(XmlEvent::CData(s)) => out.push_str(&s),
            Ok(XmlEvent::StartElement { name, .. }) if name.local_name == "tab" => out.push('\t'),
            Ok(XmlEvent::StartElement { name, .. }) if name.local_name == "br" => out.push('\n'),
            Ok(XmlEvent::EndElement { name }) if matches!(name.local_name.as_str(), "p" | "h" | "tr") => {
                if !out.ends_with('\n') { out.push('\n'); }
            }
            Err(_) => break,
            _ => {}
        }
    }
    clean_lines(&out)
}

fn cp1252(byte: u8) -> Option<char> {
    Some(match byte {
        0x80 => '€', 0x82 => '‚', 0x83 => 'ƒ', 0x84 => '„', 0x85 => '…', 0x86 => '†',
        0x87 => '‡', 0x88 => 'ˆ', 0x89 => '‰', 0x8A => 'Š', 0x8B => '‹', 0x8C => 'Œ',
        0x8E => 'Ž', 0x91 => '‘', 0x92 => '’', 0x93 => '“', 0x94 => '”', 0x95 => '•',
        0x96 => '–', 0x97 => '—', 0x98 => '˜', 0x99 => '™', 0x9A => 'š', 0x9B => '›',
        0x9C => 'œ', 0x9E => 'ž', 0x9F => 'Ÿ',
        0x81 | 0x8D | 0x8F | 0x90 | 0x9D => return None,
        b => b as char,
    })
}

fn skip_rtf_group(peek: std::iter::Peekable<std::str::Chars<'_>>) -> bool {
    let mut it = peek;
    if it.next() != Some('\\') { return false; }
    match it.next() {
        Some('*') => true,
        Some(c) if c.is_ascii_alphabetic() => {
            let mut word = String::from(c);
            while word.len() < 16 {
                match it.next() {
                    Some(ch) if ch.is_ascii_alphabetic() => word.push(ch),
                    _ => break,
                }
            }
            matches!(
                word.as_str(),
                "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict"
                    | "header" | "headerl" | "headerr" | "headerf"
                    | "footer" | "footerl" | "footerr" | "footerf" | "object"
            )
        }
        _ => false,
    }
}

/// Extract readable text from an RTF document.
fn strip_rtf(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    let mut skip_group = 0usize;
    let mut depth = 0usize;
    let mut uc_stack = vec![1usize];
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                depth += 1;
                let cur_uc = *uc_stack.last().unwrap_or(&1);
                uc_stack.push(cur_uc);
                if skip_group == 0 && skip_rtf_group(chars.clone()) {
                    skip_group = depth;
                }
            }
            '}' => {
                if skip_group == depth { skip_group = 0; }
                depth = depth.saturating_sub(1);
                if uc_stack.len() > 1 { uc_stack.pop(); }
            }
            '\\' if skip_group == 0 => {
                let Some(next) = chars.next() else { break };
                match next {
                    '\\' | '{' | '}' => out.push(next),
                    '~' => out.push(' '),
                    '_' => out.push('-'),
                    '\n' | '\r' => out.push('\n'),
                    '\'' => {
                        if let (Some(a), Some(b)) = (chars.next(), chars.next()) {
                            if let Ok(byte) = u8::from_str_radix(&format!("{a}{b}"), 16) {
                                if let Some(ch) = cp1252(byte) { out.push(ch); }
                            }
                        }
                    }
                    c if c.is_ascii_alphabetic() => {
                        let mut word = String::from(c);
                        while chars.peek().is_some_and(|ch| ch.is_ascii_alphabetic()) {
                            word.push(chars.next().unwrap());
                        }
                        let mut num_str = String::new();
                        if chars.peek() == Some(&'-') { num_str.push(chars.next().unwrap()); }
                        while chars.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                            num_str.push(chars.next().unwrap());
                        }
                        let num = num_str.parse::<i32>().ok();
                        if chars.peek() == Some(&' ') { chars.next(); }
                        match word.as_str() {
                            "par" | "line" => out.push('\n'),
                            "tab" => out.push('\t'),
                            "uc" => {
                                if let Some(n @ 0..=16) = num {
                                    if let Some(top) = uc_stack.last_mut() { *top = n as usize; }
                                }
                            }
                            "u" => {
                                if let Some(n) = num {
                                    let code = if n < 0 { (n + 65536) as u32 } else { n as u32 };
                                    if let Some(ch) = char::from_u32(code) { out.push(ch); }
                                    let skip = *uc_stack.last().unwrap_or(&1);
                                    for _ in 0..skip {
                                        match chars.peek() {
                                            None | Some('{' | '}') => break,
                                            Some('\\') => {
                                                chars.next();
                                                if chars.peek() == Some(&'\'') {
                                                    chars.next();
                                                    let _ = chars.next();
                                                    let _ = chars.next();
                                                } else {
                                                    let _ = chars.next();
                                                }
                                            }
                                            Some(_) => { chars.next(); }
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            '\r' | '\n' => {}
            _ if skip_group == 0 => out.push(c),
            _ => {}
        }
    }
    clean_lines(&out)
}

fn le_u16(b: &[u8], at: usize) -> Option<u16> {
    let s = b.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn le_u32(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Read one named entry from ZIP bytes via its central directory, with strict size bounds.
fn zip_entry_bytes(data: &[u8], want: &str) -> Option<Vec<u8>> {
    if data.len() < 22 || data.len() as u64 > MAX_ZIP_FILE { return None; }
    let min_eocd = data.len().saturating_sub(22 + 65_535);
    let mut eocd = None;
    for i in (min_eocd..=data.len() - 22).rev() {
        if data.get(i..i + 4) == Some(b"PK\x05\x06") {
            let comment_len = le_u16(data, i + 20)? as usize;
            if i.checked_add(22)?.checked_add(comment_len)? == data.len() {
                eocd = Some(i);
                break;
            }
        }
    }
    let eocd = eocd?;
    let entries = le_u16(data, eocd + 10)? as usize;
    if entries > MAX_ZIP_ENTRIES { return None; }
    let cd_size = le_u32(data, eocd + 12)? as usize;
    let cd_off = le_u32(data, eocd + 16)? as usize;
    let cd_end = cd_off.checked_add(cd_size)?;
    if cd_end > eocd { return None; }

    let mut pos = cd_off;
    for _ in 0..entries {
        if pos.checked_add(46)? > cd_end || data.get(pos..pos + 4) != Some(b"PK\x01\x02") {
            return None;
        }
        let method = le_u16(data, pos + 10)?;
        let comp = le_u32(data, pos + 20)? as usize;
        let uncomp = le_u32(data, pos + 24)? as usize;
        let name_len = le_u16(data, pos + 28)? as usize;
        let extra_len = le_u16(data, pos + 30)? as usize;
        let comment_len = le_u16(data, pos + 32)? as usize;
        let local_off = le_u32(data, pos + 42)? as usize;
        let name_end = pos.checked_add(46)?.checked_add(name_len)?;
        let next = name_end.checked_add(extra_len)?.checked_add(comment_len)?;
        if next > cd_end { return None; }
        let name = std::str::from_utf8(data.get(pos + 46..name_end)?).ok();
        pos = next;
        if name != Some(want) { continue; }
        if uncomp > MAX_ZIP_ENTRY || comp > MAX_ZIP_ENTRY { return None; }
        if local_off.checked_add(30)? > cd_off || data.get(local_off..local_off + 4) != Some(b"PK\x03\x04") {
            return None;
        }
        let l_name = le_u16(data, local_off + 26)? as usize;
        let l_extra = le_u16(data, local_off + 28)? as usize;
        let start = local_off.checked_add(30)?.checked_add(l_name)?.checked_add(l_extra)?;
        let end = start.checked_add(comp)?;
        if end > cd_off { return None; }
        let payload = data.get(start..end)?;
        return match method {
            0 => (comp == uncomp && payload.len() <= MAX_ZIP_ENTRY).then(|| payload.to_vec()),
            8 => {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(payload)
                    .take((MAX_ZIP_ENTRY + 1) as u64)
                    .read_to_end(&mut out)
                    .ok()?;
                (out.len() <= MAX_ZIP_ENTRY && out.len() == uncomp).then_some(out)
            }
            _ => None,
        };
    }
    None
}

fn zip_entry(path: &Path, entry: &str) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_ZIP_FILE { return None; }
    let data = read_capped(path, MAX_ZIP_FILE + 1)?;
    if data.len() as u64 > MAX_ZIP_FILE { return None; }
    zip_entry_bytes(&data, entry)
}

#[cfg(windows)]
fn pdf_text_windows(path: &Path, stop: &dyn Fn() -> bool) -> String {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    };
    use std::time::Instant;
    use windows::{
        Data::Pdf::PdfDocument,
        Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
        Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    };
    if stop() || !crate::capture::ocr::mta() { return String::new(); }
    let Ok(meta) = std::fs::metadata(path) else { return String::new() };
    if meta.len() > MAX_ZIP_FILE { return String::new(); }
    let Some(bytes) = read_capped(path, MAX_ZIP_FILE) else { return String::new() };
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    let started = Instant::now();
    if std::thread::Builder::new().spawn(move || {
        if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
            let _ = tx.send(String::new());
            return;
        }
        let text = (|| -> windows::core::Result<String> {
            let stream = InMemoryRandomAccessStream::new()?;
            let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
            writer.WriteBytes(&bytes)?;
            writer.StoreAsync()?.join()?;
            stream.Seek(0)?;
            let doc = PdfDocument::LoadFromStreamAsync(&stream)?.join()?;
            let count = doc.PageCount()?.min(3);
            let mut pages = Vec::new();
            for i in 0..count {
                if flag.load(Ordering::Relaxed) { break; }
                let page = doc.GetPage(i)?;
                let img = InMemoryRandomAccessStream::new()?;
                page.RenderToStreamAsync(&img)?.join()?;
                if flag.load(Ordering::Relaxed) { break; }
                if let Ok((_, text)) = crate::capture::ocr::recognize_stream(&img) {
                    if !text.is_empty() { pages.push(text); }
                }
            }
            Ok(clean_lines(&pages.join("\n")))
        })().unwrap_or_default();
        unsafe { RoUninitialize() };
        let _ = tx.send(text);
    }).is_err() {
        return String::new();
    }
    while started.elapsed() < Duration::from_secs(6) && !stop() {
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(text) => return text,
            Err(mpsc::RecvTimeoutError::Disconnected) => return String::new(),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    cancel.store(true, Ordering::Relaxed);
    String::new()
}

/// Extract readable text from a resume file. Returns empty string on failure or unsupported format.
pub(crate) fn extract_text(path: &Path, stop: &dyn Fn() -> bool) -> String {
    if stop() { return String::new(); }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "txt" | "md" => read_capped(path, 262_144)
            .map(|b| clean_lines(&String::from_utf8_lossy(&b)))
            .unwrap_or_default(),
        "rtf" => read_capped(path, 262_144)
            .map(|b| strip_rtf(&String::from_utf8_lossy(&b)))
            .unwrap_or_default(),
        #[cfg(windows)]
        "pdf" => pdf_text_windows(path, stop),
        #[cfg(target_os = "android")]
        "pdf" => pdf_text(path, stop),
        #[cfg(not(any(windows, target_os = "android")))]
        "pdf" => run_tool(Command::new("pdftotext").arg("-layout").arg(path).arg("-"), stop)
            .map(|b| clean_lines(&String::from_utf8_lossy(&b)))
            .unwrap_or_else(|| { #[cfg(target_os = "linux")] { pdf_text(path, stop) } #[cfg(not(target_os = "linux"))] { String::new() } }),
        "docx" => zip_entry(path, "word/document.xml").map(|b| xml_text(&b)).unwrap_or_default(),
        "odt" => zip_entry(path, "content.xml").map(|b| xml_text(&b)).unwrap_or_default(),
        #[cfg(target_os = "linux")]
        "doc" => run_tool(Command::new("antiword").arg(path), stop)
            .map(|b| clean_lines(&String::from_utf8_lossy(&b)))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// The text of a PDF without a tool of the system. The file comes from anywhere: a broken one must not end the task.
#[cfg(any(target_os = "android", target_os = "linux", test))]
fn pdf_text(path: &Path, stop: &dyn Fn() -> bool) -> String {
    let Some(raw) = read_capped(path, 4 << 20) else { return String::new() };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || { let _ = tx.send(std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(&raw).unwrap_or_default()).unwrap_or_default()); });
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_secs(6) && !stop() {
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(text) => return clean_lines(&text),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {}
        }
    }
    String::new()
}

pub(crate) fn resume_want() -> Want {
    Want {
        words: vec!["resume".into()],
        kind: Kind::Of(RESUME_EXTS),
        latest: true,
        ..Default::default()
    }
}

/// Pick up to 3 resume candidates from ranked results and extract text from the top one.
pub(crate) fn from_found(found: Vec<files::Found>, stop: &dyn Fn() -> bool) -> Vec<(PathBuf, String)> {
    found.into_iter().filter(|f| !f.folder).map(|f| f.path).take(3).enumerate().map(|(i, p)| {
        let t = if i == 0 { extract_text(&p, stop) } else { String::new() };
        (p, t)
    }).collect()
}

/// Find the person's resume candidates via `files::by_hand` and extract text from the top one.
#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn find_resumes(stop: &dyn Fn() -> bool) -> Vec<(PathBuf, String)> {
    from_found(files::by_hand(&resume_want(), stop), stop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Build a minimal valid ZIP archive in memory (method 0 = stored, 8 = deflate).
    fn make_zip(entries: &[(&str, &[u8], u16)], override_uncomp: Option<u32>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for &(name, raw, method) in entries {
            let payload = if method == 8 {
                let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                enc.write_all(raw).unwrap();
                enc.finish().unwrap()
            } else {
                raw.to_vec()
            };
            let local_off = out.len() as u32;
            let comp = payload.len() as u32;
            let uncomp = override_uncomp.unwrap_or(raw.len() as u32);
            let nlen = name.len() as u16;
            // Local file header
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes()); // time/date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc
            out.extend_from_slice(&comp.to_le_bytes());
            out.extend_from_slice(&uncomp.to_le_bytes());
            out.extend_from_slice(&nlen.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&payload);
            // Central directory entry
            cd.extend_from_slice(b"PK\x01\x02");
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&method.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&comp.to_le_bytes());
            cd.extend_from_slice(&uncomp.to_le_bytes());
            cd.extend_from_slice(&nlen.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&local_off.to_le_bytes());
            cd.extend_from_slice(name.as_bytes());
        }
        let cd_off = out.len() as u32;
        let cd_size = cd.len() as u32;
        out.extend_from_slice(&cd);
        // End of central directory
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn extracts_text_from_txt_docx_and_odt_zips() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("Asha_Resume.txt");
        std::fs::write(&txt, "Asha Rao\n\nasha@example.com\nSkills: Rust\n").unwrap();
        assert_eq!(extract_text(&txt, &|| false), "Asha Rao\nasha@example.com\nSkills: Rust");

        let docx_xml = br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Asha Rao</w:t></w:r></w:p><w:p><w:r><w:t>asha@example.com</w:t></w:r></w:p></w:body></w:document>"#;
        let docx = dir.path().join("Asha_Resume.docx");
        std::fs::write(&docx, make_zip(&[("word/document.xml", docx_xml, 8)], None)).unwrap();
        assert_eq!(extract_text(&docx, &|| false), "Asha Rao\nasha@example.com");

        let odt_xml = br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:text><text:p>Asha Rao</text:p><text:p>Engineer</text:p></office:text></office:body></office:document-content>"#;
        let odt = dir.path().join("Asha_CV.odt");
        std::fs::write(&odt, make_zip(&[("content.xml", odt_xml, 0)], None)).unwrap();
        assert_eq!(extract_text(&odt, &|| false), "Asha Rao\nEngineer");
    }

    #[test]
    fn zip_reader_rejects_damaged_and_lying_archives_without_panicking() {
        // Damaged / truncated / garbage
        for bad in [&[][..], b"not a zip", b"PK\x05\x06\x00\x00", &[0u8; 64]] {
            assert!(zip_entry_bytes(bad, "word/document.xml").is_none());
        }
        let mut truncated = make_zip(&[("word/document.xml", b"<p>ok</p>", 8)], None);
        truncated.truncate(truncated.len() - 5);
        assert!(zip_entry_bytes(&truncated, "word/document.xml").is_none());

        // Lying uncompressed size (claims 2 bytes when deflated payload expands to 50)
        let lying_small = make_zip(&[("word/document.xml", &[b'a'; 50], 8)], Some(2));
        assert!(zip_entry_bytes(&lying_small, "word/document.xml").is_none());

        // Lying uncompressed size over the 4 MB entry cap
        let lying_huge = make_zip(&[("word/document.xml", b"<p>hi</p>", 8)], Some((MAX_ZIP_ENTRY + 1) as u32));
        assert!(zip_entry_bytes(&lying_huge, "word/document.xml").is_none());

        // Deflate bomb: header claims 10 bytes, actual stream expands past MAX_ZIP_ENTRY
        let bomb = make_zip(&[("word/document.xml", &vec![b'x'; MAX_ZIP_ENTRY + 64], 8)], Some(10));
        assert!(zip_entry_bytes(&bomb, "word/document.xml").is_none());
    }

    #[test]
    fn strip_rtf_skips_metadata_groups_and_decodes_unicode_and_cp1252() {
        let rtf = concat!(
            r"{\rtf1\ansi",
            r"{\fonttbl\f0 Arial;}",
            r"{\info{\title Secret Meta}}",
            r"{\pict 01020304}",
            r"{\header Header text}",
            r"{\footer Footer text}",
            r"{\object Embedded}",
            r"Jos\'e9 M\'fcller \'96 Pe\'f1a\'92s CV\par ",
            r"R\u233?sum\u233? \u8211\'96 Engineer\par}",
        );
        assert_eq!(strip_rtf(rtf), "José Müller – Peña’s CV\nRésumé – Engineer");
    }

    #[test]
    fn respects_stop_and_only_reads_top_resume() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("Resume_2026.txt");
        let second = dir.path().join("Old_CV.txt");
        std::fs::write(&first, "Asha Rao\nEngineer").unwrap();
        std::fs::write(&second, "Old text").unwrap();

        assert_eq!(extract_text(&first, &|| true), "");
        let found = vec![
            files::Found { path: first.clone(), ..Default::default() },
            files::Found { path: second.clone(), ..Default::default() },
        ];
        let res = from_found(found, &|| false);
        assert_eq!(res.len(), 2);
        assert_eq!(res[0], (first, "Asha Rao\nEngineer".into()));
        assert_eq!(res[1], (second, String::new()));
    }

    #[test]
    fn resume_ranking_finds_cv_and_never_source_code() {
        const DAY: u64 = 86_400;
        let now = 1000 * DAY;
        let home = Path::new("/home/me");
        let mk = |rel: &str, days_ago: u64| files::Found {
            path: home.join(rel),
            changed: now - days_ago * DAY,
            ..Default::default()
        };
        let all = vec![
            mk("Documents/Asha CV.pdf", 2),
            mk("Documents/Old Resume.pdf", 30),
            mk("code/resume.rs", 0),
            mk("code/resume.ts", 0),
            mk("Documents/resume.py", 0),
            mk("code/resume.md", 0),
        ];
        let ranked: Vec<String> = files::rank(&resume_want(), all, home, now)
            .into_iter()
            .map(|f| f.path.strip_prefix(home).unwrap().display().to_string())
            .collect();
        assert_eq!(ranked, ["Documents/Asha CV.pdf", "Documents/Old Resume.pdf", "code/resume.md"]);
    }

    #[test]
    fn a_pdf_is_read_without_a_tool_and_a_broken_one_harms_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("Sample_Resume.pdf");
        let page = "BT /F1 12 Tf 72 700 Td [(M) -20 (aya Lin)] TJ 0 -20 Td (Product Designer) Tj ET";
        let parts = ["<</Type/Catalog/Pages 2 0 R>>".to_owned(), "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>".into(),
            format!("<</Length {}>>stream\n{page}\nendstream", page.len()), "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".into()];
        let (mut out, mut at) = ("%PDF-1.4\n".to_owned(), vec![]);
        for (i, p) in parts.iter().enumerate() { at.push(out.len()); out += &format!("{} 0 obj\n{p}\nendobj\n", i + 1); }
        let xref = out.len();
        out += &format!("xref\n0 6\n0000000000 65535 f \n{}trailer<</Size 6/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF", at.iter().map(|a| format!("{a:010} 00000 n \n")).collect::<String>());
        std::fs::write(&pdf, &out).unwrap();
        let text = pdf_text(&pdf, &|| false);
        assert!(text.contains("Maya Lin") && text.contains("Product Designer"), "{text:?}");
        std::fs::write(&pdf, &out[..out.len() / 2]).unwrap();
        pdf_text(&pdf, &|| false);
    }
}
