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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::ModeChoice;
    use ferroshot_core::geometry::Rect;

    #[test]
    fn every_capture_mode_has_its_own_target() {
        for (choice, target) in [
            (ModeChoice::FullScreen, Some(Target::CurrentMonitor)),
            (ModeChoice::CurrentMonitor, Some(Target::CurrentMonitor)),
            (ModeChoice::ActiveWindow, Some(Target::ActiveWindow)),
            (
                ModeChoice::WindowUnderCursor,
                Some(Target::WindowUnderCursor),
            ),
            (ModeChoice::Region, None),
        ] {
            assert_eq!(target_of(&choice.mode()), target);
        }
    }

    #[test]
    fn a_region_that_is_already_known_is_not_asked_for() {
        let region = Rect::new(1, 2, 300, 200);
        let target = target_of(&CaptureMode::Region(region));
        assert_eq!(target, Some(Target::Region(region)));
    }
}
