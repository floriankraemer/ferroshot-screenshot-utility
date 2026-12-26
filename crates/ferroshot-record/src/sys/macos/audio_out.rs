//! Moves the mixed tracks from the mixer into the writer.

use super::pcm;
use super::shared::Shared;
use super::writer::Writer;
use crate::Result;
use crate::audio::CHANNELS;
use std::collections::VecDeque;
use std::thread;
use std::time::{Duration, Instant};

/// Chunks kept while the encoder is busy; older ones become a gap instead of growing without end.
const BACKLOG: usize = 600;

#[derive(Default)]
struct Pending {
    chunks: VecDeque<Vec<f32>>,
    /// Sample frames already written or given up, which is the time of the next chunk.
    position: u64,
}

impl Pending {
    fn take(&mut self) -> Option<(Vec<f32>, u64)> {
        let chunk = self.chunks.pop_front()?;
        let start = self.position;
        self.position += (chunk.len() / CHANNELS) as u64;
        Some((chunk, start))
    }

    fn write(&mut self, writer: &mut Writer, track: usize) -> Result<()> {
        while writer.audio_ready(track) {
            let Some((chunk, start)) = self.take() else {
                break;
            };
            writer.append_audio(track, &*pcm::sample_buffer(&chunk, start)?)?;
        }
        Ok(())
    }
}

pub struct AudioOut {
    tracks: Vec<Pending>,
}

impl AudioOut {
    pub fn new(tracks: usize) -> Self {
        Self {
            tracks: std::iter::repeat_with(Pending::default)
                .take(tracks)
                .collect(),
        }
    }

    pub fn advance(&mut self, shared: &Shared, writer: &mut Writer, until: Duration) -> Result<()> {
        loop {
            let Some(mixed) = shared.mixer().mix(until) else {
                break;
            };
            self.queue(mixed);
        }
        self.write(writer)
    }

    fn queue(&mut self, mixed: Vec<Vec<f32>>) {
        for (pending, chunk) in self.tracks.iter_mut().zip(mixed) {
            pending.chunks.push_back(chunk);
            if pending.chunks.len() > BACKLOG {
                pending.take();
            }
        }
    }

    fn write(&mut self, writer: &mut Writer) -> Result<()> {
        let mut tracks = self.tracks.iter_mut().enumerate();
        tracks.try_for_each(|(track, pending)| pending.write(writer, track))
    }

    /// Writes what is left, giving a busy encoder a moment.
    pub fn flush(&mut self, writer: &mut Writer) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.tracks.iter().any(|t| !t.chunks.is_empty()) && Instant::now() < deadline {
            self.write(writer)?;
            thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }
}
