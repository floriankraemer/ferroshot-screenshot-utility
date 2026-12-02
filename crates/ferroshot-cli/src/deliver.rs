use crate::Env;
use crate::clipboard::ClipboardSink;
use crate::error::CliError;
use crate::plan::{Dest, Output};
use ferroshot_core::encode::{ImageFormat, encode_to_bytes, save, save_new};
use ferroshot_core::naming::candidate_paths;
use image::RgbaImage;
use std::path::{Path, PathBuf};

pub fn deliver(
    output: &Output,
    quality: u8,
    image: &RgbaImage,
    title: Option<&str>,
    clipboard: &dyn ClipboardSink,
    env: &mut Env,
) -> Result<(), CliError> {
    let saved = write_destination(&output.dest, quality, image, title, env)?;
    if output.copy_image {
        clipboard.set_image(image).map_err(CliError::output)?;
    }
    match saved.filter(|_| output.copy_path) {
        Some(path) => copy_path(&path, clipboard),
        None => Ok(()),
    }
}

fn copy_path(path: &Path, clipboard: &dyn ClipboardSink) -> Result<(), CliError> {
    let absolute = std::path::absolute(path).map_err(CliError::output)?;
    clipboard
        .set_text(&absolute.to_string_lossy())
        .map_err(CliError::output)
}

fn write_destination(
    dest: &Dest,
    quality: u8,
    image: &RgbaImage,
    title: Option<&str>,
    env: &mut Env,
) -> Result<Option<PathBuf>, CliError> {
    match dest {
        Dest::ClipboardOnly => Ok(None),
        Dest::Stdout => write_stdout(image, env).map(|()| None),
        Dest::File { path, format } => save_file(image, path, *format, quality).map(Some),
        Dest::Auto {
            dir,
            template,
            format,
        } => save_auto(dir, template, *format, quality, image, title, env).map(Some),
    }
}

fn write_stdout(image: &RgbaImage, env: &mut Env) -> Result<(), CliError> {
    let bytes = encode_to_bytes(image, ImageFormat::Png, 100).map_err(CliError::output)?;
    env.stdout.write_all(&bytes).map_err(CliError::output)
}

fn save_file(
    image: &RgbaImage,
    path: &Path,
    format: ImageFormat,
    quality: u8,
) -> Result<PathBuf, CliError> {
    save(image, path, format, quality).map_err(CliError::output)?;
    Ok(path.to_owned())
}

fn save_auto(
    dir: &Path,
    template: &str,
    format: ImageFormat,
    quality: u8,
    image: &RgbaImage,
    title: Option<&str>,
    env: &mut Env,
) -> Result<PathBuf, CliError> {
    std::fs::create_dir_all(dir).map_err(CliError::output)?;
    let candidates = candidate_paths(
        dir,
        template,
        &env.now,
        title.unwrap_or(""),
        format.extension(),
    );
    let path = save_new(image, candidates, format, quality).map_err(CliError::output)?;
    writeln!(env.stdout, "{}", path.display()).map_err(CliError::output)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::ClipboardError;
    use ferroshot_core::naming::DateTimeParts;
    use image::Rgba;

    struct NoClipboard;

    impl ClipboardSink for NoClipboard {
        fn set_image(&self, _: &RgbaImage) -> Result<(), ClipboardError> {
            Ok(())
        }

        fn set_text(&self, _: &str) -> Result<(), ClipboardError> {
            Ok(())
        }
    }

    const NOW: DateTimeParts = DateTimeParts {
        year: 2026,
        month: 1,
        day: 2,
        hour: 3,
        minute: 4,
        second: 5,
    };

    fn auto_output(dir: &Path, template: &str) -> Output {
        Output {
            dest: Dest::Auto {
                dir: dir.to_path_buf(),
                template: template.into(),
                format: ImageFormat::Png,
            },
            copy_image: false,
            copy_path: false,
        }
    }

    fn deliver_once(output: &Output, title: Option<&str>) -> String {
        let image = RgbaImage::from_pixel(2, 2, Rgba([1, 2, 3, 255]));
        let (mut input, mut stdout, mut stderr) = (&b""[..], Vec::new(), Vec::new());
        let mut env = Env {
            now: NOW,
            stdin: &mut input,
            stdout: &mut stdout,
            stderr: &mut stderr,
        };
        deliver(output, 90, &image, title, &NoClipboard, &mut env).unwrap();
        String::from_utf8(stdout).unwrap()
    }

    #[test]
    fn auto_save_uses_the_title_and_counts_like_the_gui() {
        let dir = tempfile::tempdir().unwrap();
        let output = auto_output(dir.path(), "%T_%d");
        let first = deliver_once(&output, Some("Term"));
        let second = deliver_once(&output, Some("Term"));
        assert_eq!(
            first.trim(),
            dir.path().join("Term_1.png").display().to_string()
        );
        assert_eq!(
            second.trim(),
            dir.path().join("Term_2.png").display().to_string()
        );
    }

    #[test]
    fn auto_save_never_replaces_a_file_without_a_counter() {
        let dir = tempfile::tempdir().unwrap();
        let taken = dir.path().join("shot.png");
        std::fs::write(&taken, b"mine").unwrap();
        let printed = deliver_once(&auto_output(dir.path(), "shot"), None);
        assert_eq!(
            printed.trim(),
            dir.path().join("shot-2.png").display().to_string()
        );
        assert_eq!(std::fs::read(&taken).unwrap(), b"mine");
    }
}
