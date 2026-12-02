//! Wayland sessions: the compositor hides windows, pointer and monitors, so the only portable way to
//! see the screen is the xdg-desktop-portal Screenshot request.

use crate::capture::cursor::CursorImage;
use crate::capture::screen::{Screen, WindowInfo};
use crate::capture::{Capture, CaptureError};
use crate::geometry::{Monitor, Point, Rect};
use ashpd::desktop::ResponseError;
use ashpd::desktop::screenshot::Screenshot;
use image::RgbaImage;
use std::fs;
use std::path::PathBuf;

pub struct WaylandScreen;

fn portal_error(error: ashpd::Error) -> CaptureError {
    match error {
        ashpd::Error::Response(ResponseError::Cancelled) => {
            CaptureError::PermissionDenied("the screenshot request was declined".into())
        }
        ashpd::Error::PortalNotFound(_) => CaptureError::Unsupported,
        other => CaptureError::backend(other),
    }
}

fn percent_decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes = text.bytes();
    let mut out = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            out.push(byte);
            continue;
        }
        let hex = [bytes.next()?, bytes.next()?];
        let digits = std::str::from_utf8(&hex).ok()?;
        out.push(u8::from_str_radix(digits, 16).ok()?);
    }
    Some(out)
}

fn file_path_from_uri(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let encoded = uri.strip_prefix("file://")?;
    let path = encoded.strip_prefix("localhost").unwrap_or(encoded);
    Some(PathBuf::from(std::ffi::OsString::from_vec(percent_decode(
        path,
    )?)))
}

fn request_screenshot() -> Result<Screenshot, CaptureError> {
    let request = Screenshot::request().interactive(false).modal(false);
    pollster::block_on(async { request.send().await?.response() }).map_err(portal_error)
}

fn grab() -> Result<RgbaImage, CaptureError> {
    let shot = request_screenshot()?;
    let path = file_path_from_uri(shot.uri().as_str())
        .ok_or_else(|| CaptureError::backend("the portal returned a non-file screenshot URI"))?;
    let image = image::open(&path)
        .map_err(CaptureError::backend)?
        .to_rgba8();
    fs::remove_file(&path).ok();
    Ok(image)
}

fn single_monitor(image: &RgbaImage) -> Monitor {
    Monitor {
        id: 0,
        name: "wayland".into(),
        rect: Rect::new(0, 0, image.width(), image.height()),
        scale: 1.0,
        primary: true,
    }
}

impl Screen for WaylandScreen {
    /// The portal does not enumerate outputs, so the layout is derived from one screenshot.
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError> {
        Ok(vec![single_monitor(&grab()?)])
    }

    fn pointer(&self) -> Option<Point> {
        None
    }

    fn desktop(&self) -> Result<Capture, CaptureError> {
        let image = grab()?;
        let monitor = single_monitor(&image);
        Ok(Capture {
            origin: monitor.rect,
            monitors: vec![monitor],
            image,
            title: None,
        })
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        Err(CaptureError::Unsupported)
    }

    fn cursor(&self) -> Option<CursorImage> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uri_is_decoded_to_a_path() {
        let path = file_path_from_uri("file:///home/me/Pictures/Screenshot%20from%202026.png");
        assert_eq!(
            path,
            Some(PathBuf::from("/home/me/Pictures/Screenshot from 2026.png"))
        );
    }

    #[test]
    fn non_file_and_truncated_uris_are_rejected() {
        assert_eq!(file_path_from_uri("https://example.org/a.png"), None);
        assert_eq!(file_path_from_uri("file:///tmp/a%2"), None);
    }
}
