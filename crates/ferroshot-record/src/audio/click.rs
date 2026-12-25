//! The synthesised click sound and the clicks waiting to be mixed.

use super::format::{SAMPLE_RATE, frame_at};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::time::Duration;

const LENGTH: usize = SAMPLE_RATE as usize / 40;
const ATTACK: usize = SAMPLE_RATE as usize / 2000;
const MAX_PENDING: usize = 32;

#[derive(Debug)]
pub struct Clicks {
    wave: Vec<f32>,
    pending: VecDeque<u64>,
}

impl Clicks {
    pub fn new(volume: u32) -> Self {
        let gain = volume.min(100) as f32 / 100.0;
        Self {
            wave: (0..LENGTH).map(|i| sample(i) * gain).collect(),
            pending: VecDeque::new(),
        }
    }

    /// A click reported late starts at `emitted`, the first frame not yet mixed.
    pub fn add(&mut self, at: Duration, emitted: u64) {
        if self.pending.len() == MAX_PENDING {
            self.pending.pop_front();
        }
        self.pending.push_back(frame_at(at).max(emitted));
    }

    pub fn add_to(&self, from: u64, tracks: &mut [&mut Vec<f32>]) {
        for track in tracks {
            for &start in &self.pending {
                mix_wave(&self.wave, start, from, track);
            }
        }
    }

    pub fn consume(&mut self, until: u64) {
        let length = self.wave.len() as u64;
        self.pending.retain(|start| start + length > until);
    }
}

fn mix_wave(wave: &[f32], start: u64, from: u64, track: &mut [f32]) {
    let skip = start.saturating_sub(from) as usize;
    let behind = from.saturating_sub(start) as usize;
    let pairs = track.as_chunks_mut::<2>().0.iter_mut().skip(skip);
    for (out, sample) in pairs.zip(wave.iter().skip(behind)) {
        out[0] += sample;
        out[1] += sample;
    }
}

/// A short tick: two decaying sines with an attack and a release, so it starts and ends silently.
fn sample(index: usize) -> f32 {
    let t = index as f32 / SAMPLE_RATE as f32;
    let attack = (index as f32 / ATTACK as f32).min(1.0);
    let release = ((LENGTH - 1 - index) as f32 / ATTACK as f32).min(1.0);
    let decay = (-t * 220.0).exp();
    let tone = (TAU * 2000.0 * t).sin() * 0.6 + (TAU * 3400.0 * t).sin() * 0.25;
    tone * attack * release * decay
}
