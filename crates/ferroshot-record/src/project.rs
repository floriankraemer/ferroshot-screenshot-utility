//! The layer-mode project file: versioned JSON lines, a header followed by timed entries. Pointer
//! images are stored once and referenced. It holds key labels, so on Unix it is created readable by
//! its owner only.

use crate::{InputEvent, PointerImage, RecordError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub const VERSION: u32 = 1;

/// Facts about the video that the entries refer to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Header {
    /// [`VERSION`].
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Monitor scale factor, passed to [`crate::effects::Renderer::new`].
    pub scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Input(InputEvent),
    /// The system pointer changed its shape; `None` while it is hidden.
    Pointer {
        at: Duration,
        image: Option<Arc<PointerImage>>,
    },
}

/// A project file read back, entries in the order they were written.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub header: Header,
    pub entries: Vec<Entry>,
}

impl Project {
    /// Fails on an unknown [`Header::version`]. A truncated last line, left by a crash, is skipped.
    pub fn read(_path: &Path) -> Result<Self> {
        Err(unsupported())
    }
}

/// Appends entries while recording, so a crash keeps what was written.
#[derive(Debug)]
pub struct Writer {}

impl Writer {
    pub fn create(_path: &Path, _header: &Header) -> Result<Self> {
        Err(unsupported())
    }

    pub fn write(&mut self, _entry: &Entry) -> Result<()> {
        Err(unsupported())
    }

    pub fn finish(self) -> Result<()> {
        Err(unsupported())
    }
}

/// Where the project file of the recording `video` lives.
pub fn path_for(video: &Path) -> PathBuf {
    video.with_extension("ferroshot-project")
}

fn unsupported() -> RecordError {
    RecordError::Unsupported("project files".into())
}
