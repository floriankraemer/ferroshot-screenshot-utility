//! X11 sessions through x11rb: RandR for monitors, GetImage for pixels, EWMH for windows, XFixes for the cursor.

use crate::capture::cursor::CursorImage;
use crate::capture::region::{desktop_rect, frame_from_extents};
use crate::capture::screen::{Screen, WindowInfo};
use crate::capture::{Capture, CaptureError};
use crate::geometry::{Monitor, Point, Rect};
use image::RgbaImage;
use x11rb::connection::Connection;
use x11rb::protocol::randr::{ConnectionExt as _, MonitorInfo};
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt as _, ImageFormat, ImageOrder, Window,
};
use x11rb::rust_connection::RustConnection;

const REFERENCE_DPI: f32 = 96.0;
const MAX_RESOURCE_WORDS: u32 = 100_000;
const NO_DESKTOP: u32 = u32::MAX;
const MAX_TITLE_WORDS: u32 = 256;

pub struct X11Screen {
    conn: RustConnection,
    root: Window,
    scale: f32,
}

/// The scale winit uses for the same session: `Xft.dpi` from the X resources over 96, else 1.
fn scale_from_resources(resources: &str) -> f32 {
    resources
        .lines()
        .find_map(|line| line.strip_prefix("Xft.dpi:"))
        .and_then(|value| value.trim().parse::<f32>().ok())
        .filter(|dpi| dpi.is_finite() && *dpi > 0.0)
        .map_or(1.0, |dpi| dpi / REFERENCE_DPI)
}

/// A window belongs on the current desktop when it sits there or on all of them (`0xFFFFFFFF`).
/// A window manager without virtual desktops reports neither value, so nothing is filtered.
fn on_desktop(current: Option<u32>, window: Option<u32>) -> bool {
    match (current, window) {
        (Some(current), Some(window)) => window == current || window == NO_DESKTOP,
        _ => true,
    }
}

fn resource_manager(conn: &RustConnection, root: Window) -> String {
    let property = AtomEnum::RESOURCE_MANAGER;
    let request = conn.get_property(
        false,
        root,
        property,
        AtomEnum::STRING,
        0,
        MAX_RESOURCE_WORDS,
    );
    let reply = request.ok().and_then(|cookie| cookie.reply().ok());
    reply.map_or_else(String::new, |r| {
        String::from_utf8_lossy(&r.value).into_owned()
    })
}

/// Converts a 32 bit little-endian ZPixmap (B, G, R, unused) into opaque RGBA.
fn bgrx_to_rgba(data: &[u8], width: u32, height: u32) -> Option<RgbaImage> {
    let rgba = data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[b, g, r, _]| [*r, *g, *b, 255])
        .collect();
    RgbaImage::from_raw(width, height, rgba)
}

fn coordinate(value: i32) -> Result<i16, CaptureError> {
    i16::try_from(value).map_err(CaptureError::backend)
}

fn extent(value: u32) -> Result<u16, CaptureError> {
    u16::try_from(value).map_err(CaptureError::backend)
}

impl X11Screen {
    pub fn connect() -> Result<Self, CaptureError> {
        let (conn, screen) = RustConnection::connect(None).map_err(CaptureError::backend)?;
        let root = conn.setup().roots[screen].root;
        let scale = scale_from_resources(&resource_manager(&conn, root));
        Ok(Self { conn, root, scale })
    }

    fn atom(&self, name: &str) -> Result<Atom, CaptureError> {
        let cookie = self.conn.intern_atom(false, name.as_bytes());
        let reply = cookie.map_err(CaptureError::backend)?.reply();
        reply.map(|r| r.atom).map_err(CaptureError::backend)
    }

    fn cardinals(&self, window: Window, property: &str) -> Result<Vec<u32>, CaptureError> {
        let property = self.atom(property)?;
        let cookie = self
            .conn
            .get_property(false, window, property, AtomEnum::ANY, 0, 4096)
            .map_err(CaptureError::backend)?;
        let reply = cookie.reply().map_err(CaptureError::backend)?;
        Ok(reply.value32().map(Iterator::collect).unwrap_or_default())
    }

    fn atom_name(&self, atom: Atom) -> Result<String, CaptureError> {
        let cookie = self
            .conn
            .get_atom_name(atom)
            .map_err(CaptureError::backend)?;
        let reply = cookie.reply().map_err(CaptureError::backend)?;
        Ok(String::from_utf8_lossy(&reply.name).into_owned())
    }

    fn monitor(&self, index: usize, info: &MonitorInfo) -> Result<Monitor, CaptureError> {
        Ok(Monitor {
            id: index as u32,
            name: self.atom_name(info.name)?,
            rect: Rect::new(
                i32::from(info.x),
                i32::from(info.y),
                u32::from(info.width),
                u32::from(info.height),
            ),
            scale: self.scale,
            primary: info.primary,
        })
    }

    fn root_monitor(&self) -> Result<Monitor, CaptureError> {
        let cookie = self
            .conn
            .get_geometry(self.root)
            .map_err(CaptureError::backend)?;
        let geometry = cookie.reply().map_err(CaptureError::backend)?;
        Ok(Monitor {
            id: 0,
            name: "screen".into(),
            rect: Rect::new(0, 0, u32::from(geometry.width), u32::from(geometry.height)),
            scale: self.scale,
            primary: true,
        })
    }

    fn grab(&self, area: Rect) -> Result<RgbaImage, CaptureError> {
        let cookie = self
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.root,
                coordinate(area.x)?,
                coordinate(area.y)?,
                extent(area.w)?,
                extent(area.h)?,
                !0,
            )
            .map_err(CaptureError::backend)?;
        let reply = cookie.reply().map_err(CaptureError::backend)?;
        self.require_bgrx(reply.depth)?;
        bgrx_to_rgba(&reply.data, area.w, area.h)
            .ok_or_else(|| CaptureError::backend("the X server returned a truncated image"))
    }

    fn require_bgrx(&self, depth: u8) -> Result<(), CaptureError> {
        let setup = self.conn.setup();
        let bits = setup
            .pixmap_formats
            .iter()
            .find(|f| f.depth == depth)
            .map(|f| f.bits_per_pixel);
        if bits == Some(32) && setup.image_byte_order == ImageOrder::LSB_FIRST {
            return Ok(());
        }
        Err(CaptureError::backend(format!(
            "unsupported X11 pixel format: depth {depth}, {bits:?} bits per pixel"
        )))
    }

    fn window_info(
        &self,
        id: Window,
        active: Option<u32>,
        desktop: Option<u32>,
    ) -> Result<Option<WindowInfo>, CaptureError> {
        let hidden = self.atom("_NET_WM_STATE_HIDDEN")?;
        if self.cardinals(id, "_NET_WM_STATE")?.contains(&hidden) {
            return Ok(None);
        }
        let home = self.cardinals(id, "_NET_WM_DESKTOP")?.first().copied();
        if !on_desktop(desktop, home) {
            return Ok(None);
        }
        let content = self.content_rect(id)?;
        let frame = frame_from_extents(content, self.frame_extents(id)?);
        Ok(Some(WindowInfo {
            frame,
            content,
            active: active == Some(id),
            title: self.title(id)?,
        }))
    }

    /// `_NET_WM_NAME` (UTF-8) wins over the legacy Latin-1 `WM_NAME`.
    fn title(&self, id: Window) -> Result<Option<String>, CaptureError> {
        let modern = self.text_property(id, self.atom("_NET_WM_NAME")?)?;
        if modern.is_some() {
            return Ok(modern);
        }
        self.text_property(id, AtomEnum::WM_NAME.into())
    }

    fn text_property(&self, id: Window, property: Atom) -> Result<Option<String>, CaptureError> {
        let cookie = self
            .conn
            .get_property(false, id, property, AtomEnum::ANY, 0, MAX_TITLE_WORDS)
            .map_err(CaptureError::backend)?;
        let reply = cookie.reply().map_err(CaptureError::backend)?;
        let text = String::from_utf8_lossy(&reply.value).into_owned();
        Ok(Some(text).filter(|t| !t.is_empty()))
    }

    fn content_rect(&self, id: Window) -> Result<Rect, CaptureError> {
        let size = self.conn.get_geometry(id).map_err(CaptureError::backend)?;
        let size = size.reply().map_err(CaptureError::backend)?;
        let at = self.conn.translate_coordinates(id, self.root, 0, 0);
        let at = at.map_err(CaptureError::backend)?.reply();
        let at = at.map_err(CaptureError::backend)?;
        Ok(Rect::new(
            i32::from(at.dst_x),
            i32::from(at.dst_y),
            u32::from(size.width),
            u32::from(size.height),
        ))
    }

    fn frame_extents(&self, id: Window) -> Result<[u32; 4], CaptureError> {
        let raw = self.cardinals(id, "_NET_FRAME_EXTENTS")?;
        Ok(<[u32; 4]>::try_from(raw).unwrap_or_default())
    }
}

impl Screen for X11Screen {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError> {
        let cookie = self
            .conn
            .randr_get_monitors(self.root, true)
            .map_err(CaptureError::backend)?;
        let reply = cookie.reply().map_err(CaptureError::backend)?;
        if reply.monitors.is_empty() {
            return Ok(vec![self.root_monitor()?]);
        }
        let numbered = reply.monitors.iter().enumerate();
        numbered.map(|(i, info)| self.monitor(i, info)).collect()
    }

    fn pointer(&self) -> Option<Point> {
        let reply = self.conn.query_pointer(self.root).ok()?.reply().ok()?;
        Some(Point {
            x: i32::from(reply.root_x),
            y: i32::from(reply.root_y),
        })
    }

    fn desktop(&self) -> Result<Capture, CaptureError> {
        let monitors = self.monitors()?;
        let origin = desktop_rect(&monitors);
        if origin.is_empty() {
            return Err(CaptureError::NoSuchMonitor(0));
        }
        Ok(Capture {
            image: self.grab(origin)?,
            origin,
            monitors,
            title: None,
        })
    }

    /// Needs an EWMH window manager that publishes `_NET_CLIENT_LIST_STACKING`.
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        let mut stacking = self.cardinals(self.root, "_NET_CLIENT_LIST_STACKING")?;
        if stacking.is_empty() {
            return Err(CaptureError::Unsupported);
        }
        stacking.reverse();
        let active = self
            .cardinals(self.root, "_NET_ACTIVE_WINDOW")?
            .first()
            .copied();
        let desktop = self
            .cardinals(self.root, "_NET_CURRENT_DESKTOP")?
            .first()
            .copied();
        let infos = stacking
            .into_iter()
            .map(|id| self.window_info(id, active, desktop));
        Ok(infos.filter_map(|info| info.ok().flatten()).collect())
    }

    fn cursor(&self) -> Option<CursorImage> {
        self.conn.xfixes_query_version(5, 0).ok()?.reply().ok()?;
        let cursor = self.conn.xfixes_get_cursor_image().ok()?.reply().ok()?;
        let origin = Point {
            x: i32::from(cursor.x) - i32::from(cursor.xhot),
            y: i32::from(cursor.y) - i32::from(cursor.yhot),
        };
        let (w, h) = (u32::from(cursor.width), u32::from(cursor.height));
        CursorImage::from_premultiplied_argb(&cursor.cursor_image, w, h, origin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn the_scale_follows_xft_dpi_like_winit_and_is_one_without_it() {
        assert_eq!(scale_from_resources("Xft.dpi:\t144\nXft.hinting: 1"), 1.5);
        assert_eq!(scale_from_resources("*.background: red\nXft.dpi: 96"), 1.0);
        assert_eq!(scale_from_resources("Xft.antialias: 1"), 1.0);
        assert_eq!(scale_from_resources(""), 1.0);
        assert_eq!(scale_from_resources("Xft.dpi: abc"), 1.0);
        assert_eq!(scale_from_resources("Xft.dpi: 0"), 1.0);
    }

    #[test]
    fn windows_on_other_desktops_are_not_listed_but_sticky_ones_are() {
        assert!(on_desktop(Some(1), Some(1)));
        assert!(!on_desktop(Some(1), Some(0)));
        assert!(on_desktop(Some(1), Some(NO_DESKTOP)));
        assert!(on_desktop(None, Some(3)));
        assert!(on_desktop(Some(1), None));
    }

    #[test]
    fn bgrx_becomes_opaque_rgba() {
        let image = bgrx_to_rgba(&[1, 2, 3, 0, 10, 20, 30, 7], 2, 1).unwrap();
        assert_eq!(*image.get_pixel(0, 0), Rgba([3, 2, 1, 255]));
        assert_eq!(*image.get_pixel(1, 0), Rgba([30, 20, 10, 255]));
        assert!(bgrx_to_rgba(&[0; 4], 2, 1).is_none());
    }

    #[test]
    fn coordinates_beyond_the_protocol_range_are_errors() {
        assert!(coordinate(40_000).is_err());
        assert_eq!(coordinate(-5).unwrap(), -5);
        assert!(extent(70_000).is_err());
    }
}
