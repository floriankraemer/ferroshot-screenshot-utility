use crate::Env;
use crate::clipboard::ClipboardSink;
use crate::error::CliError;
use crate::plan::{Dest, Output};
use image::RgbaImage;
use sc_core::encode::{ImageFormat, encode_to_bytes, save};
use sc_core::naming::{render_template, unique_path};
use std::path::{Path, PathBuf};

pub fn deliver(
    output: &Output,
    quality: u8,
    image: &RgbaImage,
    clipboard: &dyn ClipboardSink,
    env: &mut Env,
) -> Result<(), CliError> {
    let saved = write_destination(&output.dest, quality, image, env)?;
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
        } => save_auto(dir, template, *format, quality, image, env).map(Some),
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
    env: &mut Env,
) -> Result<PathBuf, CliError> {
    std::fs::create_dir_all(dir).map_err(CliError::output)?;
    let name = render_template(template, &env.now, "", 1);
    let path = unique_path(dir, &name, format.extension());
    save(image, &path, format, quality).map_err(CliError::output)?;
    writeln!(env.stdout, "{}", path.display()).map_err(CliError::output)?;
    Ok(path)
}
