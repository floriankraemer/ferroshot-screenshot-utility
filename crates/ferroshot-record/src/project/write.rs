use super::private;
use super::wire::{Entry, Header, Line, MAX_IMAGE_SIDE, MAX_IMAGES};
use crate::{InputEvent, InputKind, PointerImage, RecordError, Result};
use serde::Serialize;
use std::borrow::Cow;
use std::fs::File;
use std::io::{ErrorKind, Write as _};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Mice report up to 8000 positions a second. Closer ones than this are merged, which no video
/// shows and which keeps the file of a long recording inside the limits of the reader.
const MOVE_INTERVAL: Duration = Duration::from_millis(8);

/// Appends entries while recording, so a crash keeps what was written.
#[derive(Debug)]
pub struct Writer {
    file: File,
    images: Vec<Arc<PointerImage>>,
    /// The newest pointer position, while it is too close to the one written last.
    held_move: Option<InputEvent>,
    last_move: Option<Duration>,
}

impl Writer {
    /// Replaces an existing file, so that its old permissions do not carry over.
    pub fn create(path: &Path, header: &Header) -> Result<Self> {
        match std::fs::remove_file(path) {
            Err(err) if err.kind() != ErrorKind::NotFound => return Err(err.into()),
            _ => {}
        }
        let mut writer = Self {
            file: private::create(path)?,
            images: Vec::new(),
            held_move: None,
            last_move: None,
        };
        writer.line(header)?;
        Ok(writer)
    }

    pub fn write(&mut self, entry: &Entry) -> Result<()> {
        match entry {
            Entry::Input(event) if matches!(event.kind, InputKind::PointerMoved(_)) => {
                self.pointer_moved(event)
            }
            Entry::Input(event) => {
                self.flush_move()?;
                self.line(&Line::Input(Cow::Borrowed(event)))
            }
            Entry::Pointer { at, image } => {
                self.flush_move()?;
                self.pointer_image(*at, image.as_ref())
            }
        }
    }

    pub fn finish(mut self) -> Result<()> {
        self.flush_move()?;
        Ok(self.file.sync_all()?)
    }

    fn pointer_moved(&mut self, event: &InputEvent) -> Result<()> {
        self.held_move = Some(event.clone());
        let due = self
            .last_move
            .is_none_or(|last| event.at >= last + MOVE_INTERVAL);
        if due { self.flush_move() } else { Ok(()) }
    }

    fn flush_move(&mut self) -> Result<()> {
        let Some(event) = self.held_move.take() else {
            return Ok(());
        };
        self.last_move = Some(event.at);
        self.line(&Line::Input(Cow::Owned(event)))
    }

    /// An image over the limits is left out, which keeps the previous one on screen.
    fn pointer_image(&mut self, at: Duration, image: Option<&Arc<PointerImage>>) -> Result<()> {
        let Some(image) = image else {
            return self.line(&Line::Pointer { at, image: None });
        };
        match self.image_id(image)? {
            Some(id) => self.line(&Line::Pointer {
                at,
                image: Some(id),
            }),
            None => Ok(()),
        }
    }

    /// Writes the image first when it is new. `None` when it cannot be stored.
    fn image_id(&mut self, image: &Arc<PointerImage>) -> Result<Option<usize>> {
        if let Some(id) = self.images.iter().position(|known| known == image) {
            return Ok(Some(id));
        }
        let too_large = image.width > MAX_IMAGE_SIDE || image.height > MAX_IMAGE_SIDE;
        if too_large || self.images.len() == MAX_IMAGES {
            return Ok(None);
        }
        self.line(&Line::Image(Cow::Borrowed(image.as_ref())))?;
        self.images.push(image.clone());
        Ok(Some(self.images.len() - 1))
    }

    /// One unbuffered write per line.
    fn line(&mut self, value: &impl Serialize) -> Result<()> {
        let mut text = serde_json::to_vec(value)
            .map_err(|_| RecordError::Io("a project entry cannot be encoded".into()))?;
        text.push(b'\n');
        Ok(self.file.write_all(&text)?)
    }
}
