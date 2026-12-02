//! What a platform must provide so that [`compose::capture`](super::compose::capture) can serve every mode.

use super::cursor::CursorImage;
use super::{Capture, CaptureError};
use crate::geometry::{Monitor, Point, Rect};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    /// Outer rectangle including title bar and borders, in virtual desktop pixels.
    pub frame: Rect,
    /// Client area without decorations.
    pub content: Rect,
    pub active: bool,
    pub title: Option<String>,
}

/// Primitive, mode-agnostic access to one desktop session. All rectangles are physical pixels.
pub trait Screen {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError>;
    fn pointer(&self) -> Option<Point>;
    /// One shot of the whole virtual desktop. `origin` is the union of the monitors.
    fn desktop(&self) -> Result<Capture, CaptureError>;
    /// Visible top-level windows, topmost first. `Unsupported` where the platform hides them.
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError>;
    fn cursor(&self) -> Option<CursorImage>;
}
