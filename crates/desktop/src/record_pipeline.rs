pub(crate) const INSTALL: &str = "Install GStreamer tools with PipeWire or X11, video encoders and muxers.";

pub(crate) fn pipeline(mic: bool, fd: i32, has: impl Fn(&str) -> bool) -> Result<(&'static str, Vec<String>), String> {
    if !["videoconvert", "videorate", "queue", "fdsink"].into_iter().all(&has)
        || mic && (!has("audioconvert") || !has("audioresample"))
    {
        return Err(INSTALL.into());
    }
    let audio = if mic {
        let source = ["pulsesrc", "autoaudiosrc", "alsasrc"]
            .into_iter()
            .find(|s| has(s))
            .ok_or("Install a GStreamer microphone source.")?;
        Some(format!("{source} ! audioconvert ! audioresample !"))
    } else {
        None
    };
    let aac = mic.then(|| ["voaacenc", "avenc_aac", "fdkaacenc"].into_iter().find(|s| has(s))).flatten();
    let h264 = if (!mic || aac.is_some()) && has("mp4mux") && has("h264parse") {
        if has("x264enc") {
            Some("x264enc tune=zerolatency speed-preset=veryfast bitrate=6000 key-int-max=48")
        } else if has("openh264enc") {
            Some("openh264enc bitrate=6000000 gop-size=48")
        } else {
            None
        }
    } else {
        None
    };
    let (ext, encoder, mux, sound) = if let Some(enc) = h264 {
        ("mp4", format!("{enc} ! h264parse"), "mp4mux fragment-duration=1000 streamable=true", aac.unwrap_or_default())
    } else if has("vp8enc") && has("webmmux") && (!mic || has("opusenc")) {
        ("webm", "vp8enc deadline=1 target-bitrate=5000000 keyframe-max-dist=48".to_owned(), "webmmux streamable=true", "opusenc")
    } else {
        return Err(INSTALL.into());
    };
    let mut line=format!("! videoconvert ! videorate ! video/x-raw,format=I420,framerate=24/1 ! {encoder} ! queue ! mux. {mux} name=mux ! fdsink fd={fd} sync=false");
    if let Some(audio) = audio {
        line.push_str(&format!(" {audio} {sound} ! queue ! mux."));
    }
    Ok((ext, line.split_whitespace().map(String::from).collect()))
}

#[test]
fn recording_pipeline() {
    let (ext, args) = pipeline(false, 7, |_| true).unwrap();
    assert_eq!(ext, "mp4");
    assert!(args.iter().any(|a| a == "fd=7"));
    let (_, fallback) = pipeline(false, 7, |s| s != "x264enc").unwrap();
    assert!(fallback.iter().any(|a| a == "openh264enc"));
    assert!(args.iter().any(|a| a == "x264enc") && !args.iter().any(|a| a.contains("audio")));
    let (ext, args) = pipeline(true, 7, |s| s != "mp4mux").unwrap();
    assert_eq!(ext, "webm");
    assert!(args.iter().any(|a| a == "opusenc"));
    assert!(pipeline(false, 7, |_| false).is_err());
    assert!(pipeline(true, 7, |s| s != "audioresample").is_err());
    assert!(pipeline(false, 7, |s| s != "fdsink").is_err());
}

// A socket read may end anywhere inside a fragment. Keep the next moof with its media.
#[derive(Default)]
pub(crate) struct Fragments {
    pending: Vec<u8>,
    offset: usize,
}

impl Fragments {
    pub(crate) fn append(&mut self, data: &[u8], out: &mut impl std::io::Write) -> std::io::Result<()> {
        self.pending.extend_from_slice(data);
        while let Some(header) = self.pending.get(self.offset..self.offset + 8) {
            let size = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
            // The muxer emits short, length-prefixed boxes in fragmented mode.
            if !(8..=32_000_000).contains(&size) || self.offset + size > 32_000_000 {
                return Err(std::io::Error::other("Invalid recording fragment."));
            }
            if self.offset + size > self.pending.len() {
                break;
            }
            self.offset += size;
            if &header[4..] == b"mdat" {
                out.write_all(&self.pending[..self.offset])?;
                self.pending.drain(..self.offset);
                self.offset = 0;
            }
        }
        Ok(())
    }
}

#[test]
fn recording_keeps_complete_fragments() {
    let mut output = vec![];
    let mut movie = Fragments::default();
    let bytes = b"\0\0\0\x08ftyp\0\0\0\x08moof\0\0\0\x0bmdatabc";
    for chunk in bytes.chunks(3) {
        movie.append(chunk, &mut output).unwrap();
    }
    movie.append(&bytes[8..bytes.len() - 1], &mut output).unwrap();
    assert_eq!(output, bytes);
    movie.append(b"c", &mut output).unwrap();
    assert_eq!(&output[bytes.len()..], &bytes[8..]);
    assert!(movie.append(&[0; 8], &mut output).is_err());
}
