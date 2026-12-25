//! Fragmented MP4 writer on `mp4-atom`: one H.264 track and any number of AAC-LC tracks, with
//! variable frame durations. Used by the Windows backend.

use crate::{RecordError, Result};
use std::io::Write;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoConfig {
    pub width: u32,
    pub height: u32,
    /// Nominal rate; gives the duration of the last frame.
    pub fps: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioConfig {
    pub sample_rate: u32,
    pub channels: u16,
    /// Track name shown by players, such as the device name.
    pub name: String,
}

/// Writes the header lazily, when the first keyframe has delivered SPS and PPS, and then one
/// fragment at a time, so an unfinished file stays playable.
#[derive(Debug)]
pub struct Writer<W: Write> {
    _out: W,
}

impl<W: Write> Writer<W> {
    pub fn new(out: W, _video: VideoConfig, _audio: Vec<AudioConfig>) -> Result<Self> {
        Ok(Self { _out: out })
    }

    /// One Annex B access unit. The encoder must not produce B-frames (decode order is
    /// presentation order). `pts` is recording time and strictly increasing.
    pub fn write_video(&mut self, _data: &[u8], _pts: Duration, _keyframe: bool) -> Result<()> {
        Err(unsupported())
    }

    /// One raw AAC frame (no ADTS header) of 1024 samples for the audio track with index `track`.
    pub fn write_audio(&mut self, _track: usize, _frame: &[u8], _pts: Duration) -> Result<()> {
        Err(unsupported())
    }

    /// Writes the pending fragment and flushes.
    pub fn finish(self) -> Result<()> {
        Err(unsupported())
    }
}

fn unsupported() -> RecordError {
    RecordError::Unsupported("MP4 writing".into())
}
