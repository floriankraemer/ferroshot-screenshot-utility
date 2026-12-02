//! Screen capture contract. Backends live in [`sys`]; callers get one through [`default_backend`].

pub mod compose;
pub mod cursor;
pub mod region;
pub mod scaling;
pub mod screen;
pub mod sys;

use crate::geometry::{Monitor, Point, Rect};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureMode {
    FullScreen,
    CurrentMonitor,
    ActiveWindow,
    WindowUnderCursor,
    /// Virtual desktop coordinates, as reported by [`Monitor::rect`].
    Region(Rect),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureOptions {
    pub include_pointer: bool,
    pub include_decorations: bool,
    pub include_shadow: bool,
    /// Applied by the caller before it invokes the backend; backends ignore it.
    pub delay_ms: u32,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self {
            include_pointer: false,
            include_decorations: true,
            include_shadow: false,
            delay_ms: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Capture {
    pub image: RgbaImage,
    /// Where `image` sits in the virtual desktop. Its size equals the image size.
    pub origin: Rect,
    /// Monitor layout at capture time.
    pub monitors: Vec<Monitor>,
    /// Title of the captured window; `None` for every other mode and where the platform has no titles.
    pub title: Option<String>,
}

pub trait CaptureBackend: Send + Sync {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError>;
    fn capture(&self, mode: &CaptureMode, opts: &CaptureOptions) -> Result<Capture, CaptureError>;
    /// Pointer position in virtual desktop coordinates, if the platform can tell.
    fn pointer(&self) -> Option<Point>;
}

#[derive(Debug)]
pub enum CaptureError {
    /// The backend does not implement this platform or mode.
    Unsupported,
    NoSuchMonitor(u32),
    NoWindow,
    /// The region has no pixel on any monitor.
    InvalidRegion(Rect),
    /// The OS refused access, for example macOS screen recording consent.
    PermissionDenied(String),
    Backend(String),
}

impl CaptureError {
    pub fn backend(cause: impl fmt::Display) -> Self {
        Self::Backend(cause.to_string())
    }
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => f.write_str("screen capture is not supported here"),
            Self::NoSuchMonitor(id) => write!(f, "monitor {id} does not exist"),
            Self::NoWindow => f.write_str("no window to capture"),
            Self::InvalidRegion(r) => write!(
                f,
                "region {}x{} at {},{} is outside every monitor",
                r.w, r.h, r.x, r.y
            ),
            Self::PermissionDenied(why) => write!(f, "permission denied: {why}"),
            Self::Backend(why) => write!(f, "capture failed: {why}"),
        }
    }
}

impl std::error::Error for CaptureError {}

pub fn default_backend() -> Box<dyn CaptureBackend> {
    Box::new(sys::Platform)
}
