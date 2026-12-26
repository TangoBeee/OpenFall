use super::*;

/// What one window shows, as 32-bit BGRA rows from the top, and nothing of what lies over it. False
/// where Windows does not give it.
pub(super) fn pixels(hwnd: isize, (w, h): (i32, i32), data: &mut Vec<u8>) -> Result<bool> {
    data.resize(crate::capture::shot::frame_len(w, h)?, 0);
    unsafe {
        let dc = GetWindowDC(hwnd);
        if dc == 0 {
            return Err("Cannot access the window".into());
        }
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, w, h);
        ReleaseDC(hwnd, dc);
        let old = SelectObject(mem, bmp);
        let copied = old != 0 && old != -1
            && PatBlt(mem, 0, 0, w, h, 0x42) != 0 // BLACKNESS
            && PrintWindow(hwnd, mem, 2) != 0; // PW_RENDERFULLCONTENT
        SelectObject(mem, old);
        let mut info = BitmapInfo { size: 40, width: w, height: -h, planes: 1, bits: 32, ..Default::default() };
        let read = copied && GetDIBits(mem, bmp, 0, h as u32, data.as_mut_ptr(), &mut info, 0) == h;
        DeleteObject(bmp);
        DeleteDC(mem);
        Ok(read)
    }
}
/// Windows gives black where an app draws past it.
pub(super) fn black(data: &[u8]) -> bool { data.chunks_exact(4).all(|p| p[..3] == [0; 3]) }

impl Native {
    pub(super) fn frame(&mut self, full: bool) -> Result<(Rgb, [f64; 4])> {
        self.confirm_identity()?;
        self.root()?;
        let _px = PhysicalPixels::new();
        let mut r = Rect::default();
        // PrintWindow includes the invisible resize border. Use the same
        // origin for masking and for mapping clicks back to physical pixels.
        if self.pid == 0 || owner(self.hwnd) != self.pid || unsafe { GetWindowRect(self.hwnd, &mut r) } == 0 {
            return Err("Cannot identify the attached window".into());
        }
        let (w, h) = (r.right.saturating_sub(r.left), r.bottom.saturating_sub(r.top));
        let mut data = vec![];
        let ok = pixels(self.hwnd, (w, h), &mut data)?;
        let mut after = Rect::default();
        if !ok || owner(self.hwnd) != self.pid || unsafe { GetWindowRect(self.hwnd, &mut after) } == 0 || r != after
            || black(&data)
        {
            return Err("Cannot capture this window in isolation.".into());
        }
        let mut img = Rgb::from_bgra(w as usize, h as usize, &data).ok_or("The screenshot failed.")?;
        let rect = [r.left as f64, r.top as f64, w as f64, h as f64];
        if full {
            mask(&mut img, rect, self.secure.rects(rect)?);
        }
        self.confirm_identity()?;
        Ok((img, rect))
    }
}
