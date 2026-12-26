//! Buffered audio of one device, placed on the output timeline.

use super::format::{InputFormat, SAMPLE_RATE, frame_at};
use super::resample::{Frame, Resampler};
use std::collections::VecDeque;
use std::time::Duration;

/// Stamps further off than this are a gap or an overlap, not drift.
const GAP: i64 = SAMPLE_RATE as i64 / 25;
/// Most audio kept for one device; the oldest is dropped beyond it.
const CAPACITY: usize = SAMPLE_RATE as usize * 2;
/// The largest speed change used against clock drift.
const MAX_CORRECTION: f64 = 0.005;
/// Weight of a new time stamp in the smoothed error, which absorbs stamp jitter.
const SMOOTHING: f64 = 0.05;
const MAX_INPUT_RATE: u32 = 768_000;

#[derive(Debug, Default)]
pub struct DeviceBuffer {
    frames: VecDeque<Frame>,
    /// Output frame index of the first buffered frame.
    start: u64,
    error: f64,
    format: Option<InputFormat>,
    resampler: Resampler,
    lost: bool,
    pub gain: f32,
}

impl DeviceBuffer {
    pub fn new(gain: f32) -> Self {
        Self {
            gain,
            ..Self::default()
        }
    }

    pub fn lose(&mut self) {
        self.lost = true;
    }

    /// `emitted` is the number of output frames already mixed; anything older is too late.
    pub fn push(&mut self, format: InputFormat, at: Duration, samples: &[f32], emitted: u64) {
        let usable = format.channels > 0 && (1..=MAX_INPUT_RATE).contains(&format.sample_rate);
        if self.lost || !usable {
            return;
        }
        let stamp = frame_at(at);
        let error = stamp as i64 - self.end() as i64;
        let jumped = self.format != Some(format) || error.abs() > GAP;
        if jumped {
            self.restart(format);
        } else {
            self.error += (error as f64 - self.error) * SMOOTHING;
        }
        // Spreads the correction of the current error over one second.
        let correction = self.error / f64::from(SAMPLE_RATE);
        let stretch = 1.0 + correction.clamp(-MAX_CORRECTION, MAX_CORRECTION);
        let mut block = self.resampler.process(format, samples, stretch);
        if jumped {
            self.align(stamp, emitted, &mut block);
        }
        self.frames.extend(block);
        self.discard(self.frames.len().saturating_sub(CAPACITY));
    }

    fn end(&self) -> u64 {
        self.start + self.frames.len() as u64
    }

    fn restart(&mut self, format: InputFormat) {
        self.format = Some(format);
        self.resampler = Resampler::default();
        self.error = 0.0;
    }

    /// Makes `block` start at `stamp`: fills a gap with silence or trims what overlaps.
    fn align(&mut self, stamp: u64, emitted: u64, block: &mut Vec<Frame>) {
        let gap = stamp.saturating_sub(self.end());
        if self.frames.is_empty() || gap > CAPACITY as u64 {
            self.frames.clear();
            self.start = stamp.max(emitted);
        } else {
            self.frames
                .extend(std::iter::repeat_n([0.0; 2], gap as usize));
        }
        let overlap = self.end().saturating_sub(stamp) as usize;
        block.drain(..overlap.min(block.len()));
    }

    fn discard(&mut self, count: usize) {
        let count = count.min(self.frames.len());
        self.frames.drain(..count);
        self.start += count as u64;
    }

    /// Adds this device to each of `tracks` for the output frames from `from` on, one per entry of
    /// an interleaved track buffer.
    pub fn add_to(&self, from: u64, tracks: &mut [&mut Vec<f32>]) {
        for track in tracks {
            let skip = self.start.saturating_sub(from) as usize;
            let behind = from.saturating_sub(self.start) as usize;
            let pairs = track.as_chunks_mut::<2>().0.iter_mut().skip(skip);
            for (out, frame) in pairs.zip(self.frames.iter().skip(behind)) {
                out[0] += frame[0] * self.gain;
                out[1] += frame[1] * self.gain;
            }
        }
    }

    /// Drops everything before output frame `until`.
    pub fn consume(&mut self, until: u64) {
        self.discard(until.saturating_sub(self.start) as usize);
    }
}
