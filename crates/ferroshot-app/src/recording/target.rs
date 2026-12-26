//! What a recording covers in each capture mode.

use crate::mode::is_interactive;
use ferroshot_core::capture::CaptureMode;
use ferroshot_record::Target;

/// `None` when the user has to select the region first.
///
/// A recording covers one monitor at most, so the full screen is the current monitor.
pub fn target_of(mode: &CaptureMode) -> Option<Target> {
    match mode {
        _ if is_interactive(mode) => None,
        CaptureMode::FullScreen | CaptureMode::CurrentMonitor => Some(Target::CurrentMonitor),
        CaptureMode::ActiveWindow => Some(Target::ActiveWindow),
        CaptureMode::WindowUnderCursor => Some(Target::WindowUnderCursor),
        CaptureMode::Region(region) => Some(Target::Region(*region)),
    }
}
