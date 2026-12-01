use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Png,
    Jpeg,
    #[serde(rename = "webp")]
    WebP,
    Bmp,
}

impl ImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::WebP => "webp",
            Self::Bmp => "bmp",
        }
    }
}

#[derive(Debug)]
pub enum EncodeError {
    Io(std::io::Error),
    Image(String),
    Unsupported(ImageFormat),
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "cannot write the image: {err}"),
            Self::Image(why) => write!(f, "cannot encode the image: {why}"),
            Self::Unsupported(format) => {
                write!(f, "{} output is not available", format.extension())
            }
        }
    }
}

impl std::error::Error for EncodeError {}

/// Writes `img` to `path`. `quality` is 1 to 100 and only matters for lossy formats.
pub fn save(
    _img: &RgbaImage,
    _path: &Path,
    fmt: ImageFormat,
    _quality: u8,
) -> Result<(), EncodeError> {
    Err(EncodeError::Unsupported(fmt))
}
