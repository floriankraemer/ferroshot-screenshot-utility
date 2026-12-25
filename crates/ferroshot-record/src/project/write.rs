use super::wire::{Entry, Header, Line, MAX_IMAGE_SIDE, MAX_IMAGES};
use crate::{PointerImage, RecordError, Result};
use serde::Serialize;
use std::borrow::Cow;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::path::Path;
use std::sync::Arc;

/// Appends entries while recording, so a crash keeps what was written.
#[derive(Debug)]
pub struct Writer {
    file: File,
    images: Vec<Arc<PointerImage>>,
}

impl Writer {
    /// Replaces an existing file, so that its old permissions do not carry over.
    pub fn create(path: &Path, header: &Header) -> Result<Self> {
        match std::fs::remove_file(path) {
            Err(err) if err.kind() != ErrorKind::NotFound => return Err(err.into()),
            _ => {}
        }
        let mut writer = Self {
            file: owner_only().open(path)?,
            images: Vec::new(),
        };
        writer.line(header)?;
        Ok(writer)
    }

    pub fn write(&mut self, entry: &Entry) -> Result<()> {
        match entry {
            Entry::Input(event) => self.line(&Line::Input(Cow::Borrowed(event))),
            Entry::Pointer { at, image } => {
                let image = image.as_ref().map(|i| self.image_id(i)).transpose()?;
                self.line(&Line::Pointer { at: *at, image })
            }
        }
    }

    pub fn finish(self) -> Result<()> {
        Ok(self.file.sync_all()?)
    }

    /// Writes the image first when it is new.
    fn image_id(&mut self, image: &Arc<PointerImage>) -> Result<usize> {
        if let Some(id) = self.images.iter().position(|known| known == image) {
            return Ok(id);
        }
        let too_large = image.width > MAX_IMAGE_SIDE || image.height > MAX_IMAGE_SIDE;
        if too_large || self.images.len() == MAX_IMAGES {
            return Err(RecordError::Unsupported(
                "this many or this large pointer images".into(),
            ));
        }
        self.line(&Line::Image(Cow::Borrowed(image.as_ref())))?;
        self.images.push(image.clone());
        Ok(self.images.len() - 1)
    }

    /// One unbuffered write per line.
    fn line(&mut self, value: &impl Serialize) -> Result<()> {
        let mut text = serde_json::to_vec(value)
            .map_err(|_| RecordError::Io("a project entry cannot be encoded".into()))?;
        text.push(b'\n');
        Ok(self.file.write_all(&text)?)
    }
}

fn owner_only() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}
