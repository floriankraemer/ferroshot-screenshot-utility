//! The layer-mode project file: versioned JSON lines, a header followed by timed entries. Pointer
//! images are stored once and referenced. It holds key labels, so it is created readable by its owner
//! only. The reader treats the file as untrusted, and its errors never quote the content.

mod private;
mod read;
mod replay;
#[cfg(test)]
mod tests;
mod wire;
mod write;

pub use replay::{Entries, Replay};
pub use wire::{Entry, Header, Project, VERSION};
pub use write::Writer;

use std::path::{Path, PathBuf};

/// Where the project file of the recording `video` lives.
pub fn path_for(video: &Path) -> PathBuf {
    video.with_extension("ferroshot-project")
}
