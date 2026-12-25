//! Resampling to 48 kHz stereo `f32`, gain, mixing, per-device clock-drift correction, click sound
//! synthesis and track routing. Pure code: backends push what their devices deliver and pull the
//! finished tracks.

mod click;
mod device;
mod format;
mod resample;
mod routing;
#[cfg(test)]
mod tests;

pub use format::{CHANNELS, InputFormat, SAMPLE_RATE};
pub use routing::Track;

use click::Clicks;
use device::DeviceBuffer;
use ferroshot_core::settings::recording::AudioSettings;
use std::time::Duration;

/// Level above which the output is compressed instead of clipped.
const KNEE: f32 = 0.9;

/// Mixer state of one recording.
#[derive(Debug)]
pub struct Mixer {
    devices: Vec<DeviceBuffer>,
    tracks: Vec<Track>,
    clicks: Option<Clicks>,
    separate_clicks: bool,
    emitted: u64,
}

impl Mixer {
    pub fn new(audio: &AudioSettings, click_sound: bool, click_volume: u32) -> Self {
        let gain = |volume: u32| volume.min(100) as f32 / 100.0;
        Self {
            devices: audio
                .devices
                .iter()
                .map(|d| DeviceBuffer::new(gain(d.volume)))
                .collect(),
            tracks: routing::tracks(audio, click_sound),
            clicks: click_sound.then(|| Clicks::new(click_volume)),
            separate_clicks: audio.separate_click_track,
            emitted: 0,
        }
    }

    /// The tracks in output order, fixed for the whole recording so a muxer can create them up
    /// front. Empty when there is neither a device nor a click sound.
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// Interleaved samples of device `device`. `at` is the recording time of the first one
    /// (see [`crate::Timeline`]); it drives the clock-drift correction. Paused audio is not pushed.
    pub fn push(&mut self, device: usize, format: InputFormat, at: Duration, samples: &[f32]) {
        if let Some(buffer) = self.devices.get_mut(device) {
            buffer.push(format, at, samples, self.emitted);
        }
    }

    /// Plays the click sound at recording time `at`. Ignored when the click sound is off.
    pub fn click(&mut self, at: Duration) {
        if let Some(clicks) = &mut self.clicks {
            clicks.add(at, self.emitted);
        }
    }

    /// The device delivers silence from now on.
    pub fn device_lost(&mut self, device: usize) {
        if let Some(buffer) = self.devices.get_mut(device) {
            buffer.lose();
        }
    }

    /// Returns the audio from where the previous call ended up to `until`, one interleaved buffer
    /// per entry of [`Self::tracks`], all equally long. Missing input is silence, so callers pass
    /// an `until` that lags behind the present by their device latency.
    pub fn mix(&mut self, until: Duration) -> Vec<Vec<f32>> {
        let from = self.emitted;
        let until = format::frame_at(until).max(from);
        let silence = vec![0.0; (until - from) as usize * CHANNELS];
        let mut out: Vec<Vec<f32>> = vec![silence; self.tracks.len()];
        for (index, device) in self.devices.iter_mut().enumerate() {
            let mut targets = targets(&self.tracks, &mut out, |t| t.has_device(index));
            device.add_to(from, &mut targets);
            device.consume(until);
        }
        if let Some(clicks) = &mut self.clicks {
            let separate = self.separate_clicks;
            let mut targets = targets(&self.tracks, &mut out, |t| t.has_clicks(separate));
            clicks.add_to(from, &mut targets);
            clicks.consume(until);
        }
        out.iter_mut().flatten().for_each(|s| *s = limit(*s));
        self.emitted = until;
        out
    }
}

/// The buffers of the tracks that take a source.
fn targets<'a>(
    tracks: &[Track],
    out: &'a mut [Vec<f32>],
    takes: impl Fn(Track) -> bool,
) -> Vec<&'a mut Vec<f32>> {
    tracks
        .iter()
        .zip(out)
        .filter(|(track, _)| takes(**track))
        .map(|(_, buffer)| buffer)
        .collect()
}

/// Smooth limiter: unchanged below [`KNEE`], approaching 1 above it.
fn limit(sample: f32) -> f32 {
    let level = sample.abs();
    if level <= KNEE {
        return sample;
    }
    let room = 1.0 - KNEE;
    (KNEE + room * ((level - KNEE) / room).tanh()).copysign(sample)
}
