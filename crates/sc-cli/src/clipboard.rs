use arboard::{Clipboard, ImageData};
use image::RgbaImage;
use std::borrow::Cow;
use std::fmt;

#[derive(Debug)]
pub struct ClipboardError(pub String);

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "clipboard unavailable: {}", self.0)
    }
}

impl std::error::Error for ClipboardError {}

/// Where `--copy-image` and `--copy-path` put their result.
pub trait ClipboardSink {
    fn set_image(&self, image: &RgbaImage) -> Result<(), ClipboardError>;
    fn set_text(&self, text: &str) -> Result<(), ClipboardError>;
}

/// The system clipboard. X11 and Wayland clipboards live in the owning process, so on Linux it stays
/// alive until another program takes the content over or `LINUX_HOLD` has passed.
pub struct SystemClipboard;

#[cfg(target_os = "linux")]
const LINUX_HOLD: std::time::Duration = std::time::Duration::from_secs(30);

fn failure(err: arboard::Error) -> ClipboardError {
    ClipboardError(err.to_string())
}

fn setter(clipboard: &mut Clipboard) -> arboard::Set<'_> {
    let set = clipboard.set();
    #[cfg(target_os = "linux")]
    let set = arboard::SetExtLinux::wait_until(set, std::time::Instant::now() + LINUX_HOLD);
    set
}

impl ClipboardSink for SystemClipboard {
    fn set_image(&self, image: &RgbaImage) -> Result<(), ClipboardError> {
        let mut clipboard = Clipboard::new().map_err(failure)?;
        let data = ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: Cow::Borrowed(image.as_raw()),
        };
        setter(&mut clipboard).image(data).map_err(failure)
    }

    fn set_text(&self, text: &str) -> Result<(), ClipboardError> {
        let mut clipboard = Clipboard::new().map_err(failure)?;
        setter(&mut clipboard).text(text).map_err(failure)
    }
}
