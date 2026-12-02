//! Wayland sessions: the compositor hides windows, pointer and monitors, so the only portable way to
//! see the screen is the xdg-desktop-portal Screenshot request.

use crate::capture::cursor::CursorImage;
use crate::capture::screen::{Screen, WindowInfo};
use crate::capture::{Capture, CaptureError};
use crate::geometry::{Monitor, Point, Rect};
use ashpd::desktop::ResponseError;
use ashpd::desktop::screenshot::Screenshot;
use image::{ImageReader, Limits, RgbaImage};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_DIMENSION: u32 = 32_768;
const MAX_DECODE_BYTES: u64 = 1 << 30;

/// A screenshot file the portal created for this request; removed again when dropped, whatever happens next.
struct PortalFile(PathBuf);

impl Drop for PortalFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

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

/// Where a portal may put a screenshot: its document store, or the user's pictures folder.
fn allowed_roots() -> Vec<PathBuf> {
    let documents = std::env::var_os("XDG_RUNTIME_DIR").map(|dir| Path::new(&dir).join("doc"));
    let home_pictures = dirs::home_dir().map(|home| home.join("Pictures"));
    [documents, dirs::picture_dir(), home_pictures]
        .into_iter()
        .flatten()
        .collect()
}

/// The portal hands back a URI, which is only a claim: take the file only when it is a regular file, not a
/// symbolic link, and really lies inside one of `roots`. Only then is it ours to read and delete.
fn claim(path: &Path, roots: &[PathBuf]) -> Result<PortalFile, CaptureError> {
    let kind = fs::symlink_metadata(path)
        .map_err(CaptureError::backend)?
        .file_type();
    if !kind.is_file() {
        return Err(CaptureError::backend(
            "the portal screenshot is not a regular file",
        ));
    }
    let real = fs::canonicalize(path).map_err(CaptureError::backend)?;
    let inside = roots
        .iter()
        .filter_map(|root| fs::canonicalize(root).ok())
        .any(|root| real.starts_with(root));
    if !inside {
        return Err(CaptureError::backend(
            "the portal screenshot is outside the allowed folders",
        ));
    }
    Ok(PortalFile(real))
}

fn decode_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    limits
}

fn decode(path: &Path, limits: Limits) -> Result<RgbaImage, CaptureError> {
    let mut reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(CaptureError::backend)?;
    reader.limits(limits);
    Ok(reader.decode().map_err(CaptureError::backend)?.to_rgba8())
}

fn grab() -> Result<RgbaImage, CaptureError> {
    let shot = request_screenshot()?;
    let path = file_path_from_uri(shot.uri().as_str())
        .ok_or_else(|| CaptureError::backend("the portal returned a non-file screenshot URI"))?;
    let file = claim(&path, &allowed_roots())?;
    decode(&file.0, decode_limits())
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

    fn png_in(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255]))
            .save(&path)
            .unwrap();
        path
    }

    #[test]
    fn a_regular_file_inside_a_root_is_claimed_and_deleted_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let path = png_in(dir.path(), "a.png");
        let file = claim(&path, &[dir.path().to_path_buf()]).unwrap();
        assert!(path.exists());
        drop(file);
        assert!(!path.exists());
    }

    #[test]
    fn files_outside_the_roots_are_refused_and_left_alone() {
        let roots = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let path = png_in(elsewhere.path(), "a.png");
        assert!(claim(&path, &[roots.path().to_path_buf()]).is_err());
        let traversal = roots
            .path()
            .join("../")
            .join(elsewhere.path().file_name().unwrap());
        assert!(claim(&traversal.join("a.png"), &[roots.path().to_path_buf()]).is_err());
        assert!(path.exists());
    }

    #[test]
    fn symlinks_and_directories_are_refused_even_inside_a_root() {
        let dir = tempfile::tempdir().unwrap();
        let target = png_in(dir.path(), "real.png");
        let link = dir.path().join("link.png");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let roots = [dir.path().to_path_buf()];
        assert!(claim(&link, &roots).is_err());
        assert!(claim(dir.path(), &roots).is_err());
        assert!(target.exists());
    }

    #[test]
    fn decoding_honours_the_limits() {
        let dir = tempfile::tempdir().unwrap();
        let path = png_in(dir.path(), "a.png");
        assert_eq!(decode(&path, decode_limits()).unwrap().dimensions(), (8, 8));
        let mut tiny = Limits::default();
        tiny.max_image_width = Some(4);
        assert!(decode(&path, tiny).is_err());
    }

    #[test]
    fn non_file_and_truncated_uris_are_rejected() {
        assert_eq!(file_path_from_uri("https://example.org/a.png"), None);
        assert_eq!(file_path_from_uri("file:///tmp/a%2"), None);
    }
}
