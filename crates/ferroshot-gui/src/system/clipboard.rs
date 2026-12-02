//! The system clipboard behind `ferroshot_app::ClipboardSink`.

use arboard::{Clipboard, ImageData};
use ferroshot_app::{ClipboardError, ClipboardSink};
use image::RgbaImage;
use std::borrow::Cow;
use std::sync::Mutex;

/// Keeps one clipboard connection open: X11 and Wayland serve the content from the owning process,
/// so it must outlive the copy.
#[derive(Default)]
pub struct SystemClipboard {
    connection: Mutex<Option<Clipboard>>,
}

fn failure(err: arboard::Error) -> ClipboardError {
    ClipboardError(err.to_string())
}

impl SystemClipboard {
    fn with(
        &self,
        set: impl FnOnce(&mut Clipboard) -> Result<(), arboard::Error>,
    ) -> Result<(), ClipboardError> {
        let mut connection = self.connection.lock().unwrap_or_else(|e| e.into_inner());
        if connection.is_none() {
            *connection = Some(Clipboard::new().map_err(failure)?);
        }
        let clipboard = connection.as_mut().expect("the connection was just opened");
        set(clipboard).map_err(failure)
    }
}

impl ClipboardSink for SystemClipboard {
    fn set_image(&self, image: &RgbaImage) -> Result<(), ClipboardError> {
        let data = ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: Cow::Borrowed(image.as_raw()),
        };
        self.with(|clipboard| clipboard.set_image(data))
    }

    fn set_text(&self, text: &str) -> Result<(), ClipboardError> {
        self.with(|clipboard| clipboard.set_text(text))
    }
}
