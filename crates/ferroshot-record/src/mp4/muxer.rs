//! The MP4 file of a recording, written by the video and the audio thread.

use super::{AudioConfig, VideoConfig, Writer};
use crate::{RecordError, Result};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// One Annex B access unit.
pub struct Packet {
    pub data: Vec<u8>,
    pub pts: Duration,
    pub keyframe: bool,
}

/// Clones write to the same file.
#[derive(Clone)]
pub struct Muxer(Arc<Mutex<Option<Writer<BufWriter<File>>>>>);

impl Muxer {
    pub fn create(path: &Path, video: VideoConfig, audio: Vec<AudioConfig>) -> Result<Self> {
        let file = BufWriter::new(File::create(path)?);
        let writer = Writer::new(file, video, audio)?;
        Ok(Self(Arc::new(Mutex::new(Some(writer)))))
    }

    /// Writes and empties `packets`.
    pub fn write_video(&self, packets: &mut Vec<Packet>) -> Result<()> {
        if packets.is_empty() {
            return Ok(());
        }
        let mut guard = self.lock();
        let writer = guard.as_mut().ok_or_else(closed)?;
        for packet in packets.drain(..) {
            writer.write_video(&packet.data, packet.pts, packet.keyframe)?;
        }
        Ok(())
    }

    pub fn write_audio(&self, track: usize, frame: &[u8], pts: Duration) -> Result<()> {
        let mut guard = self.lock();
        guard
            .as_mut()
            .ok_or_else(closed)?
            .write_audio(track, frame, pts)
    }

    pub fn finish(&self) -> Result<()> {
        self.lock().take().ok_or_else(closed)?.finish()
    }

    fn lock(&self) -> MutexGuard<'_, Option<Writer<BufWriter<File>>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn closed() -> RecordError {
    RecordError::Backend("the video file is already closed".into())
}
