//! What a view or shortcut asks the app to do. Views raise actions, `App` executes them.

use ferroshot_app::editor::Tool;
use ferroshot_app::mode::ModeChoice;
use ferroshot_app::recording::RecordChoice;
use ferroshot_core::capture::CaptureMode;
use ferroshot_core::geometry::Rect;
use ferroshot_core::settings::Settings;

/// The capture options the main window edits. The delay is in whole seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub delay_secs: u32,
    pub on_click: bool,
    pub pointer: bool,
    pub decorations: bool,
    pub shadow: bool,
    pub quit_after: bool,
}

impl Options {
    pub fn of(settings: &Settings) -> Self {
        Self {
            delay_secs: settings.delay_ms / 1000,
            on_click: settings.capture_on_click,
            pointer: settings.include_pointer,
            decorations: settings.include_decorations,
            shadow: settings.include_shadow,
            quit_after: settings.quit_after_output,
        }
    }

    /// Writes the options into `settings`. A delay that did not change keeps its milliseconds.
    pub fn write_to(self, settings: &mut Settings) {
        if self.delay_secs != settings.delay_ms / 1000 {
            settings.delay_ms = self.delay_secs * 1000;
        }
        settings.capture_on_click = self.on_click;
        settings.include_pointer = self.pointer;
        settings.include_decorations = self.decorations;
        settings.include_shadow = self.shadow;
        settings.quit_after_output = self.quit_after;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordAction {
    /// Starts a recording of the chosen target, or ends the one that is running or counting down.
    Toggle,
    TogglePause,
    ToggleKeys,
    Choose(RecordChoice),
    /// The target list is being opened.
    RefreshTargets,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportAction {
    Open,
    /// Asks for the project file of an earlier recording.
    Browse,
    Start,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Record(RecordAction),
    Export(ExportAction),
    RefreshDevices,
    PickRecordingFolder,
    /// A capture with the mode and options picked in the main window.
    TakeScreenshot,
    /// A capture of one mode, for tray and shortcuts.
    Capture(CaptureMode),
    SetMode(ModeChoice),
    SetOptions(Options),
    Save,
    SaveAs,
    CopyToClipboard,
    CopyPath,
    OpenFolder,
    OpenWith,
    Discard,
    /// Stops a capture in progress.
    Cancel,
    Undo,
    Redo,
    SelectTool(Tool),
    OpenSettings,
    PickSaveFolder,
    /// The settings window changed something.
    ApplySettings,
    CloseSettings,
    Quit,
    /// The region overlay confirmed this desktop rectangle.
    ConfirmRegion(Rect),
    CancelRegion,
    /// The pointer was clicked while a capture waits for it.
    Clicked,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_round_trip_through_the_settings() {
        let mut settings = Settings {
            delay_ms: 1500,
            ..Settings::default()
        };
        let options = Options::of(&settings);
        assert_eq!(options.delay_secs, 1);
        options.write_to(&mut settings);
        assert_eq!(settings.delay_ms, 1500);
        let changed = Options {
            delay_secs: 3,
            pointer: true,
            quit_after: true,
            ..options
        };
        changed.write_to(&mut settings);
        assert_eq!(settings.delay_ms, 3000);
        assert!(settings.include_pointer && settings.quit_after_output);
        assert_eq!(Options::of(&settings), changed);
    }
}
