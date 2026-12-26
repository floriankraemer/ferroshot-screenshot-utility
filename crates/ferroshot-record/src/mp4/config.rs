//! What the writer and the reader both know about the tracks.

pub(super) const VIDEO_TIMESCALE: u32 = 90_000;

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
