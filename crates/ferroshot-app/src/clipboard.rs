use image::RgbaImage;
use std::fmt;

#[derive(Debug)]
pub struct ClipboardError(pub String);

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "clipboard unavailable: {}", self.0)
    }
}

impl std::error::Error for ClipboardError {}

/// Where the application puts results. The GUI implements it over the system clipboard.
pub trait ClipboardSink {
    fn set_image(&self, image: &RgbaImage) -> Result<(), ClipboardError>;
    fn set_text(&self, text: &str) -> Result<(), ClipboardError>;
}
