use super::xcap_screen::XcapScreen;
use crate::capture::{
    Capture, CaptureBackend, CaptureError, CaptureMode, CaptureOptions, compose, screen::Screen,
};
use crate::geometry::{Monitor, Point};
use objc2_core_graphics::{CGEvent, CGPreflightScreenCaptureAccess};

/// xcap reports logical points; [`XcapScreen`] converts them to one physical pixel grid.
pub struct MacBackend;

fn cursor_position() -> Option<Point> {
    let event = CGEvent::new(None)?;
    let at = CGEvent::location(Some(&event));
    Some(Point {
        x: at.x.round() as i32,
        y: at.y.round() as i32,
    })
}

fn screen() -> XcapScreen {
    XcapScreen {
        logical_points: true,
        pointer: cursor_position,
    }
}

fn require_screen_recording() -> Result<(), CaptureError> {
    if CGPreflightScreenCaptureAccess() {
        return Ok(());
    }
    Err(CaptureError::PermissionDenied(
        "allow Screen Recording for this app in System Settings > Privacy & Security".into(),
    ))
}

impl CaptureBackend for MacBackend {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError> {
        screen().monitors()
    }

    fn capture(&self, mode: &CaptureMode, opts: &CaptureOptions) -> Result<Capture, CaptureError> {
        require_screen_recording()?;
        compose::capture(&screen(), mode, opts)
    }

    fn pointer(&self) -> Option<Point> {
        screen().pointer()
    }
}
