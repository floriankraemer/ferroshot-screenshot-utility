use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage, RgbaImage};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::Cursor;
use std::path::{Path, PathBuf};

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

/// Picks the format from a file extension, case-insensitively (`jpg`/`jpeg` both map to JPEG).
pub fn format_from_path(path: &Path) -> Option<ImageFormat> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some(ImageFormat::Png),
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "webp" => Some(ImageFormat::WebP),
        "bmp" => Some(ImageFormat::Bmp),
        _ => None,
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

impl From<std::io::Error> for EncodeError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<image::ImageError> for EncodeError {
    fn from(err: image::ImageError) -> Self {
        Self::Image(err.to_string())
    }
}

/// Encodes `img` in memory, for the clipboard or stdout. `quality` is 1 to 100 and only matters for JPEG.
pub fn encode_to_bytes(
    img: &RgbaImage,
    fmt: ImageFormat,
    quality: u8,
) -> Result<Vec<u8>, EncodeError> {
    if fmt == ImageFormat::Jpeg {
        return encode_jpeg(img, quality);
    }
    let mut out = Cursor::new(Vec::new());
    let format = match fmt {
        ImageFormat::Png => image::ImageFormat::Png,
        ImageFormat::WebP => image::ImageFormat::WebP,
        _ => image::ImageFormat::Bmp,
    };
    img.write_to(&mut out, format)?;
    Ok(out.into_inner())
}

fn encode_jpeg(img: &RgbaImage, quality: u8) -> Result<Vec<u8>, EncodeError> {
    let rgb = flatten_on_white(img);
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100)).write_image(
        rgb.as_raw(),
        rgb.width(),
        rgb.height(),
        ExtendedColorType::Rgb8,
    )?;
    Ok(out)
}

fn flatten_on_white(img: &RgbaImage) -> RgbImage {
    RgbImage::from_fn(img.width(), img.height(), |x, y| {
        let [r, g, b, a] = img.get_pixel(x, y).0;
        let over_white = |c: u8| {
            let alpha = u32::from(a);
            let blended = u32::from(c) * alpha + 255 * (255 - alpha);
            ((blended + 127) / 255) as u8
        };
        Rgb([over_white(r), over_white(g), over_white(b)])
    })
}

/// Writes `img` to `path` through a temp file in the same directory, so a failed write never leaves a
/// truncated screenshot behind. `quality` is 1 to 100 and only matters for lossy formats.
pub fn save(
    img: &RgbaImage,
    path: &Path,
    fmt: ImageFormat,
    quality: u8,
) -> Result<(), EncodeError> {
    let bytes = encode_to_bytes(img, fmt, quality)?;
    write_atomic(path, &bytes)?;
    Ok(())
}

/// Writes `bytes` to a temp file next to `path` and renames it over `path`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = temp_sibling(path);
    let result = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn temp_sibling(path: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(".{}.tmp", std::process::id()));
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn sample() -> RgbaImage {
        RgbaImage::from_fn(8, 6, |x, y| Rgba([(x * 30) as u8, (y * 40) as u8, 99, 255]))
    }

    #[test]
    fn lossless_formats_round_trip() {
        for fmt in [ImageFormat::Png, ImageFormat::Bmp, ImageFormat::WebP] {
            let bytes = encode_to_bytes(&sample(), fmt, 90).unwrap();
            let back = image::load_from_memory(&bytes).unwrap().to_rgba8();
            assert_eq!(back, sample(), "{fmt:?}");
        }
    }

    #[test]
    fn jpeg_flattens_transparency_onto_white() {
        let clear = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
        let bytes = encode_to_bytes(&clear, ImageFormat::Jpeg, 95).unwrap();
        let back = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert!(back.pixels().all(|p| p.0.iter().all(|&c| c >= 250)));
    }

    #[test]
    fn flatten_blends_half_transparent_pixels() {
        let img = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 0, 128]));
        let px = flatten_on_white(&img).get_pixel(0, 0).0;
        assert!(px.iter().all(|&c| (126..=128).contains(&c)), "{px:?}");
    }

    #[test]
    fn lower_jpeg_quality_makes_smaller_files() {
        let noisy = RgbaImage::from_fn(64, 64, |x, y| {
            Rgba([(x * y) as u8, (x ^ y) as u8, (x + y) as u8, 255])
        });
        let low = encode_to_bytes(&noisy, ImageFormat::Jpeg, 10).unwrap();
        let high = encode_to_bytes(&noisy, ImageFormat::Jpeg, 100).unwrap();
        assert!(low.len() < high.len());
    }

    #[test]
    fn save_writes_the_file_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        save(&sample(), &path, ImageFormat::Png, 90).unwrap();
        save(&sample(), &path, ImageFormat::Png, 90).unwrap();
        assert_eq!(image::open(&path).unwrap().to_rgba8(), sample());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_save_keeps_the_old_file_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("taken");
        std::fs::create_dir(&target).unwrap();
        assert!(save(&sample(), &target, ImageFormat::Png, 90).is_err());
        assert!(target.is_dir());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn format_from_path_is_case_insensitive() {
        assert_eq!(
            format_from_path(Path::new("a/B.JPEG")),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(
            format_from_path(Path::new("x.webp")),
            Some(ImageFormat::WebP)
        );
        assert_eq!(format_from_path(Path::new("x.txt")), None);
        assert_eq!(format_from_path(Path::new("noext")), None);
    }
}
