//! The capture modes the main window offers. `CaptureMode::Region` carries a rectangle; the choice does not.

use ferroshot_core::capture::CaptureMode;
use ferroshot_core::geometry::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeChoice {
    FullScreen,
    CurrentMonitor,
    ActiveWindow,
    WindowUnderCursor,
    Region,
}

impl ModeChoice {
    pub const ALL: [ModeChoice; 5] = [
        Self::FullScreen,
        Self::CurrentMonitor,
        Self::ActiveWindow,
        Self::WindowUnderCursor,
        Self::Region,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::FullScreen => "mode.full_screen",
            Self::CurrentMonitor => "mode.current_monitor",
            Self::ActiveWindow => "mode.active_window",
            Self::WindowUnderCursor => "mode.window_under_cursor",
            Self::Region => "mode.region",
        }
    }

    pub fn of(mode: &CaptureMode) -> Self {
        match mode {
            CaptureMode::FullScreen => Self::FullScreen,
            CaptureMode::CurrentMonitor => Self::CurrentMonitor,
            CaptureMode::ActiveWindow => Self::ActiveWindow,
            CaptureMode::WindowUnderCursor => Self::WindowUnderCursor,
            CaptureMode::Region(_) => Self::Region,
        }
    }

    /// The region choice yields an empty rectangle: the user draws it on the overlay.
    pub fn mode(self) -> CaptureMode {
        match self {
            Self::FullScreen => CaptureMode::FullScreen,
            Self::CurrentMonitor => CaptureMode::CurrentMonitor,
            Self::ActiveWindow => CaptureMode::ActiveWindow,
            Self::WindowUnderCursor => CaptureMode::WindowUnderCursor,
            Self::Region => CaptureMode::Region(Rect::default()),
        }
    }
}

/// A region capture without a rectangle asks the user to select one.
pub fn is_interactive(mode: &CaptureMode) -> bool {
    matches!(mode, CaptureMode::Region(rect) if rect.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_round_trips_through_its_mode() {
        for choice in ModeChoice::ALL {
            assert_eq!(ModeChoice::of(&choice.mode()), choice);
        }
    }

    #[test]
    fn only_a_region_without_a_rectangle_is_interactive() {
        assert!(is_interactive(&ModeChoice::Region.mode()));
        assert!(!is_interactive(&CaptureMode::Region(Rect::new(0, 0, 4, 4))));
        assert!(!is_interactive(&CaptureMode::FullScreen));
    }

    #[test]
    fn every_choice_has_an_english_label() {
        for choice in ModeChoice::ALL {
            let key = choice.label_key();
            assert_ne!(crate::i18n::t(key), key);
        }
    }
}
