use super::xcap_screen::XcapScreen;
use crate::capture::{
    Capture, CaptureBackend, CaptureError, CaptureMode, CaptureOptions, compose, screen::Screen,
};
use crate::geometry::{Monitor, Point};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Coordinates are physical pixels: the GUI process is per-monitor DPI aware.
pub struct WindowsBackend;

fn cursor_position() -> Option<Point> {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` is a valid, writable POINT for the duration of the call.
    let ok = unsafe { GetCursorPos(&mut at) };
    (ok != 0).then_some(Point { x: at.x, y: at.y })
}

fn screen() -> XcapScreen {
    XcapScreen {
        logical_points: false,
        pointer: cursor_position,
    }
}

impl CaptureBackend for WindowsBackend {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError> {
        screen().monitors()
    }

    fn capture(&self, mode: &CaptureMode, opts: &CaptureOptions) -> Result<Capture, CaptureError> {
        compose::capture(&screen(), mode, opts)
    }

    fn pointer(&self) -> Option<Point> {
        screen().pointer()
    }
}
