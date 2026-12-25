//! One module per screen region. Each renders state and returns the `Action`s the user raised.

/// Space around the content of every window and dialog.
pub const CONTENT_PADDING: i8 = 12;

pub mod click_catcher;
pub mod editor;
pub mod effects_preview;
pub mod export;
pub mod main_window;
pub mod notifications;
pub mod overlay;
pub mod record_bar;
pub mod selection;
pub mod settings;
pub mod tiles;
pub mod toolbar;
pub mod welcome;
