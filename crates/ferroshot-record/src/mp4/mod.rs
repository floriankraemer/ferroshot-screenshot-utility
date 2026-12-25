//! Fragmented MP4 writer on `mp4-atom`: one H.264 track and any number of AAC-LC tracks, with
//! variable frame durations. Used by the Windows backend.

mod annexb;
mod config;
mod fragment;
mod init;
mod read;
#[cfg(test)]
mod tests;

pub use config::{AudioConfig, VideoConfig};
pub use read::{AudioPacket, Reader, video_duration};

use crate::{RecordError, Result};
use config::VIDEO_TIMESCALE;
use fragment::{Run, Sample};
use mp4_atom::Avcc;
use std::io::Write;
use std::time::Duration;

const AAC_SAMPLES: u32 = 1024;

#[derive(Debug, Default)]
struct AudioTrack {
    /// Decode time of the first queued frame, set by the first frame written.
    decode_time: Option<u64>,
    frames: Vec<Vec<u8>>,
}

/// The newest video sample, whose duration the next one decides.
struct Pending {
    data: Vec<u8>,
    time: u64,
    keyframe: bool,
}

/// Writes the header lazily, when the first keyframe has delivered SPS and PPS, and then one
/// fragment at a time, so an unfinished file stays playable.
pub struct Writer<W: Write> {
    out: W,
    video: VideoConfig,
    audio: Vec<AudioConfig>,
    tracks: Vec<AudioTrack>,
    pending: Option<Pending>,
    queue: Vec<Sample>,
    queue_time: u64,
    sequence: u32,
}

impl<W: Write> Writer<W> {
    pub fn new(out: W, video: VideoConfig, audio: Vec<AudioConfig>) -> Result<Self> {
        let fits = |v: u32| v > 0 && v <= u32::from(u16::MAX);
        if !fits(video.width) || !fits(video.height) || video.fps == 0 {
            return Err(RecordError::Unsupported("this video size".into()));
        }
        let tracks = audio.iter().map(|_| AudioTrack::default()).collect();
        Ok(Self {
            out,
            video,
            audio,
            tracks,
            pending: None,
            queue: Vec::new(),
            queue_time: 0,
            sequence: 0,
        })
    }

    /// One Annex B access unit. The encoder must not produce B-frames (decode order is
    /// presentation order). `pts` is recording time and strictly increasing.
    pub fn write_video(&mut self, data: &[u8], pts: Duration, keyframe: bool) -> Result<()> {
        let unit = annexb::parse(data);
        if self.pending.is_none() && !self.start(unit.sps, unit.pps, keyframe)? {
            // Nothing can be decoded before the first keyframe.
            return Ok(());
        }
        let mut time = ticks(pts);
        if let Some(previous) = self.pending.take() {
            time = time.max(previous.time + 1);
            let duration = (time - previous.time) as u32;
            self.enqueue(previous, duration);
        }
        if keyframe && !self.queue.is_empty() {
            self.flush_fragment()?;
        }
        self.pending = Some(Pending {
            data: unit.sample,
            time,
            keyframe,
        });
        Ok(())
    }

    /// One raw AAC frame (no ADTS header) of 1024 samples for the audio track with index `track`.
    pub fn write_audio(&mut self, track: usize, frame: &[u8], pts: Duration) -> Result<()> {
        let rate = self.audio.get(track).map(|a| a.sample_rate);
        let (Some(rate), Some(queue)) = (rate, self.tracks.get_mut(track)) else {
            return Err(RecordError::Backend("unknown audio track".into()));
        };
        queue
            .decode_time
            .get_or_insert((pts.as_secs_f64() * f64::from(rate)).round() as u64);
        queue.frames.push(frame.to_vec());
        Ok(())
    }

    /// Writes the pending fragment and flushes.
    pub fn finish(mut self) -> Result<()> {
        let Some(last) = self.pending.take() else {
            return Err(RecordError::Backend("no video frame was encoded".into()));
        };
        let duration = VIDEO_TIMESCALE / self.video.fps;
        self.enqueue(last, duration);
        self.flush_fragment()?;
        Ok(self.out.flush()?)
    }

    /// Writes `ftyp` and `moov` once a keyframe with parameter sets arrives.
    fn start(&mut self, sps: Option<&[u8]>, pps: Option<&[u8]>, keyframe: bool) -> Result<bool> {
        let (Some(sps), Some(pps), true) = (sps, pps, keyframe) else {
            return Ok(false);
        };
        let avcc = Avcc::new(sps, pps).map_err(failed)?;
        let header = init::header(&self.video, &self.audio, avcc).map_err(failed)?;
        self.out.write_all(&header)?;
        Ok(true)
    }

    fn enqueue(&mut self, sample: Pending, duration: u32) {
        if self.queue.is_empty() {
            self.queue_time = sample.time;
        }
        self.queue.push(Sample {
            data: sample.data,
            duration,
            keyframe: sample.keyframe,
        });
    }

    fn flush_fragment(&mut self) -> Result<()> {
        let mut runs = vec![Run {
            track_id: 1,
            decode_time: self.queue_time,
            samples: std::mem::take(&mut self.queue),
        }];
        let audio = self.tracks.iter_mut().enumerate();
        runs.extend(audio.filter_map(|(index, track)| audio_run(index, track)));
        self.sequence += 1;
        let fragment = fragment::encode(self.sequence, &runs).map_err(failed)?;
        self.out.write_all(&fragment)?;
        Ok(self.out.flush()?)
    }
}

fn audio_run(index: usize, track: &mut AudioTrack) -> Option<Run> {
    if track.frames.is_empty() {
        return None;
    }
    let decode_time = track.decode_time?;
    let samples: Vec<_> = track.frames.drain(..).map(audio_sample).collect();
    track.decode_time = Some(decode_time + samples.len() as u64 * u64::from(AAC_SAMPLES));
    Some(Run {
        track_id: index as u32 + 2,
        decode_time,
        samples,
    })
}

fn audio_sample(data: Vec<u8>) -> Sample {
    Sample {
        data,
        duration: AAC_SAMPLES,
        keyframe: true,
    }
}

fn ticks(pts: Duration) -> u64 {
    (pts.as_secs_f64() * f64::from(VIDEO_TIMESCALE)).round() as u64
}

fn failed(err: mp4_atom::Error) -> RecordError {
    RecordError::Backend(format!("MP4: {err}"))
}
