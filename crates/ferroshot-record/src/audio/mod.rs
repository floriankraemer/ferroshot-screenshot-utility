//! Resampling to 48 kHz stereo `f32`, gain, mixing, per-device clock-drift correction, click sound
//! synthesis and track routing. Pure code: backends push what their devices deliver and pull the
//! finished tracks.

use ferroshot_core::settings::recording::AudioSettings;
use std::time::Duration;

pub const SAMPLE_RATE: u32 = 48_000;
/// Interleaved channels of every mixed track.
pub const CHANNELS: usize = 2;

/// Format of the samples a device delivers, already converted to `f32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

/// Content of one output track. Devices are indices into [`AudioSettings::devices`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Track {
    /// All devices, plus the clicks unless they have their own track.
    Mixed,
    /// One device. With no separate click track the first device track also carries the clicks.
    Device(usize),
    Clicks,
}

/// Mixer state of one recording.
#[derive(Debug)]
pub struct Mixer {}

impl Mixer {
    pub fn new(_audio: &AudioSettings, _click_sound: bool, _click_volume: u32) -> Self {
        Self {}
    }

    /// The tracks in output order, fixed for the whole recording so a muxer can create them up
    /// front. Empty when there is neither a device nor a click sound.
    pub fn tracks(&self) -> &[Track] {
        &[]
    }

    /// Interleaved samples of device `device`. `at` is the recording time of the first one
    /// (see [`crate::Timeline`]); it drives the clock-drift correction. Paused audio is not pushed.
    pub fn push(&mut self, _device: usize, _format: InputFormat, _at: Duration, _samples: &[f32]) {}

    /// Plays the click sound at recording time `at`. Ignored when the click sound is off.
    pub fn click(&mut self, _at: Duration) {}

    /// The device delivers silence from now on.
    pub fn device_lost(&mut self, _device: usize) {}

    /// Returns the audio from where the previous call ended up to `until`, one interleaved buffer
    /// per entry of [`Self::tracks`], all equally long. Missing input is silence, so callers pass
    /// an `until` that lags behind the present by their device latency.
    pub fn mix(&mut self, _until: Duration) -> Vec<Vec<f32>> {
        Vec::new()
    }
}
