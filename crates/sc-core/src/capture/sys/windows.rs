use crate::capture::{Capture, CaptureBackend, CaptureError, CaptureMode, CaptureOptions};
use crate::geometry::{Monitor, Point};

pub struct WindowsBackend;

impl CaptureBackend for WindowsBackend {
    fn monitors(&self) -> Result<Vec<Monitor>, CaptureError> {
        Err(CaptureError::Unsupported)
    }

    fn capture(
        &self,
        _mode: &CaptureMode,
        _opts: &CaptureOptions,
    ) -> Result<Capture, CaptureError> {
        Err(CaptureError::Unsupported)
    }

    fn pointer(&self) -> Option<Point> {
        None
    }
}
