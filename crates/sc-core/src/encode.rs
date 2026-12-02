use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage, RgbaImage};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{Cursor, ErrorKind, Write};
use std::path::{Path, PathBuf};
use tempfile::{Builder, NamedTempFile};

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
/// truncated screenshot behind. An existing file is replaced. `quality` is 1 to 100 and only matters for lossy formats.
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

/// Like [`save`], but takes the first of `candidates` that is free, so a file that appears between the
/// existence check and the write is never overwritten. Returns the path that was written.
pub fn save_new(
    img: &RgbaImage,
    candidates: impl IntoIterator<Item = PathBuf>,
    fmt: ImageFormat,
    quality: u8,
) -> Result<PathBuf, EncodeError> {
    let bytes = encode_to_bytes(img, fmt, quality)?;
    for path in candidates {
        match write_new(&path, &bytes) {
            Ok(()) => return Ok(path),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err.into()),
        }
    }
    Err(std::io::Error::new(ErrorKind::AlreadyExists, "no free file name").into())
}

/// Writes `bytes` to a private temp file next to `path`, flushes it to disk and renames it over `path`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let staged = stage(path, bytes)?;
    staged.persist(path).map(drop).map_err(|err| err.error)
}

/// Like [`write_atomic`], but fails with `AlreadyExists` instead of replacing a file.
pub fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let staged = stage(path, bytes)?;
    staged
        .persist_noclobber(path)
        .map(drop)
        .map_err(|err| err.error)
}

/// The temp file has a random name, is created exclusively and is private (mode 0600 on Unix).
fn stage(path: &Path, bytes: &[u8]) -> std::io::Result<NamedTempFile> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = Builder::new()
        .prefix(".speccraft-")
        .suffix(".tmp")
        .tempfile_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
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
    fn write_new_refuses_to_replace_and_keeps_the_old_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        write_new(&path, b"first").unwrap();
        let err = write_new(&path, b"second").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn save_new_skips_taken_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let taken = dir.path().join("a.png");
        std::fs::write(&taken, b"mine").unwrap();
        let free = dir.path().join("b.png");
        let candidates = [taken.clone(), free.clone()];
        let written = save_new(&sample(), candidates, ImageFormat::Png, 90).unwrap();
        assert_eq!(written, free);
        assert_eq!(std::fs::read(&taken).unwrap(), b"mine");
    }

    #[test]
    fn save_new_without_a_free_candidate_fails() {
        let dir = tempfile::tempdir().unwrap();
        let taken = dir.path().join("a.png");
        std::fs::write(&taken, b"mine").unwrap();
        let err = save_new(&sample(), [taken], ImageFormat::Png, 90).unwrap_err();
        assert!(matches!(err, EncodeError::Io(e) if e.kind() == ErrorKind::AlreadyExists));
    }

    #[cfg(unix)]
    #[test]
    fn written_files_are_private_and_the_temp_name_is_unpredictable() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        write_atomic(&path, b"x").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let first = stage(&path, b"x").unwrap();
        let second = stage(&path, b"x").unwrap();
        assert_ne!(first.path(), second.path());
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_symlink_at_the_old_temp_name_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::write(&victim, b"keep").unwrap();
        let old_name = dir.path().join(".a.png.1.tmp");
        std::os::unix::fs::symlink(&victim, &old_name).unwrap();
        write_atomic(&dir.path().join("a.png"), b"new").unwrap();
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep");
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
