//! Conversion of device samples to 48 kHz stereo frames.

use super::format::{InputFormat, SAMPLE_RATE};

pub type Frame = [f32; 2];

/// Linear interpolation that carries its position across blocks.
// ponytail: no low-pass filter, so content above 24 kHz of faster devices aliases; use a windowed
// sinc if 96 kHz sources matter.
#[derive(Debug)]
pub struct Resampler {
    /// Position of the next output frame; 0 is `previous`, 1 the first frame of the next block.
    phase: f64,
    previous: Frame,
}

impl Default for Resampler {
    fn default() -> Self {
        Self {
            phase: 1.0,
            previous: [0.0; 2],
        }
    }
}

impl Resampler {
    /// `stretch` above 1 yields more output than the nominal rates would, for drift correction.
    /// Channels after the second one are dropped.
    pub fn process(&mut self, format: InputFormat, samples: &[f32], stretch: f64) -> Vec<Frame> {
        let channels = usize::from(format.channels);
        let count = samples.len() / channels;
        if count == 0 {
            return Vec::new();
        }
        let frame = |index: usize| -> Frame {
            let start = index * channels;
            let left = finite(samples[start]);
            let right = if channels == 1 {
                left
            } else {
                finite(samples[start + 1])
            };
            [left, right]
        };
        let step = f64::from(format.sample_rate) / (f64::from(SAMPLE_RATE) * stretch);
        let mut out = Vec::with_capacity((count as f64 / step) as usize + 1);
        while self.phase < count as f64 {
            let index = self.phase as usize;
            let t = (self.phase - index as f64) as f32;
            let from = index.checked_sub(1).map_or(self.previous, &frame);
            let to = frame(index);
            out.push([0, 1].map(|c| from[c] + (to[c] - from[c]) * t));
            self.phase += step;
        }
        self.phase -= count as f64;
        self.previous = frame(count - 1);
        out
    }
}

fn finite(sample: f32) -> f32 {
    if sample.is_finite() { sample } else { 0.0 }
}
