//! UI-agnostic application layer: capture session, post-capture output, editor and region models,
//! hotkeys, single-instance guard, clipboard port and translations. No egui.

pub mod clipboard;
pub mod clock;
pub mod i18n;

pub use clipboard::{ClipboardError, ClipboardSink};
pub use sc_core::settings::AfterCapture;
pub use session::{Session, State};
