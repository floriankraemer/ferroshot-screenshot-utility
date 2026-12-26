//! The types of a project file and its lines.

use crate::{InputEvent, PointerImage};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

pub const VERSION: u32 = 1;

/// Longest line, header or entry, in bytes. The largest pointer image needs up to 4 bytes of text
/// for each of its bytes.
pub const MAX_LINE: usize = 5 << 20;
/// Pointer images and their sides, so a file cannot make the reader allocate without bound.
pub const MAX_IMAGES: usize = 1024;
pub const MAX_IMAGE_SIDE: u32 = 512;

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

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Line<'a> {
    Input(Cow<'a, InputEvent>),
    /// Defines the image with the next free id, counting from 0.
    Image(Cow<'a, PointerImage>),
    Pointer {
        at: Duration,
        image: Option<usize>,
    },
}
