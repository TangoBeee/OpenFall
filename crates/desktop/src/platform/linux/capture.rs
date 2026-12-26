use super::*;

impl Native {
    pub(super) fn frame(&mut self, full: bool) -> Result<(Rgb, [f64; 4])> {
        self.confirm_identity()?;
        let r = self.extents()?;
        crate::capture::shot::frame_len(r[2] as i32, r[3] as i32)?;
        let (mut img, at) = if wayland() {
            self.remote(r)?;
            // Portal consent can take time. Refresh password bounds after it.
            if full {
                self.read()?;
            }
            (self.remote(r)?.capture()?, r)
        } else {
            x11::capture(self.pid()?, &self.title, r)?
        };
        if self.extents()? != r {
            return Err("The window moved during capture".into());
        }
        if full {
            mask(&mut img, at, self.secure.rects(r)?);
        }
        self.confirm_identity()?;
        Ok((img, at))
    }
}

pub fn displays() -> Vec<(String, [f64; 4])> {
    use x11rb::{connection::Connection, protocol::{randr::ConnectionExt as _, xproto::ConnectionExt as _}};
    if wayland() {
        // The compositor owns placement and does not expose global coordinates.
        return vec![];
    }
    let Ok((c, screen)) = x11rb::connect(None) else { return vec![] };
    let root = c.setup().roots[screen].root;
    let Some(reply) = c.randr_get_monitors(root, true).ok().and_then(|q| q.reply().ok()) else { return vec![] };
    reply.monitors.into_iter().filter_map(|m| {
        let id = String::from_utf8(c.get_atom_name(m.name).ok()?.reply().ok()?.name).ok()?;
        Some((id, [m.x.into(), m.y.into(), m.width.into(), m.height.into()]))
    }).collect()
}
