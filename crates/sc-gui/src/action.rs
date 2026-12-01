//! What a view or shortcut asks the app to do. Views raise actions, `App` executes them.

use sc_core::capture::CaptureMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Capture(CaptureMode),
    SelectRegion,
    Save,
    CopyToClipboard,
    Undo,
    Redo,
    OpenSettings,
    Quit,
}
