//! UI-agnostic application layer: capture session state machine, clipboard port and translations. No egui.

pub mod clipboard;
pub mod i18n;
pub mod session;

pub use clipboard::{ClipboardError, ClipboardSink};
pub use sc_core::settings::AfterCapture;
pub use session::{Session, State};
