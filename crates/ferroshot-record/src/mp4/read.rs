//! Reads back the audio of a file written by the Ferroshot writer, fragment by fragment, so that an
//! export can copy the packets unchanged without holding the whole recording in memory.

use super::config::{AudioConfig, VIDEO_TIMESCALE};
use crate::{RecordError, Result};
use mp4_atom::{Any, Codec, Moof, Moov, ReadFrom, Trak, TrunEntry};
use std::io::Read;
use std::time::Duration;

/// One raw AAC frame.
#[derive(Debug, PartialEq, Eq)]
pub struct AudioPacket {
    /// Index into [`Reader::tracks`].
    pub track: usize,
    pub pts: Duration,
    pub data: Vec<u8>,
}

pub struct Reader<R> {
    input: R,
    tracks: Vec<AudioConfig>,
    ids: Vec<u32>,
    moof: Option<(Moof, usize)>,
}

impl<R: Read> Reader<R> {
    pub fn new(mut input: R) -> Result<Self> {
        let moov = loop {
            match next_atom(&mut input)? {
                Some(Any::Moov(moov)) => break moov,
                Some(_) => {}
                None => return Err(invalid()),
            }
        };
        let (ids, tracks) = audio_tracks(&moov);
        Ok(Self {
            input,
            tracks,
            ids,
            moof: None,
        })
    }

    pub fn tracks(&self) -> &[AudioConfig] {
        &self.tracks
    }

    /// The audio packets of the next fragment; `None` at the end of the file.
    pub fn next_fragment(&mut self) -> Result<Option<Vec<AudioPacket>>> {
        // A recording cut short by a crash ends in a partial box, which is the end of the file.
        while let Ok(Some(atom)) = next_atom(&mut self.input) {
            match atom {
                Any::Moof(moof) => {
                    let size = encoded_size(&moof)?;
                    self.moof = Some((moof, size));
                }
                Any::Mdat(mdat) => return Ok(Some(self.packets(&mdat.data))),
                _ => {}
            }
        }
        Ok(None)
    }

    fn packets(&mut self, data: &[u8]) -> Vec<AudioPacket> {
        let Some((moof, moof_size)) = self.moof.take() else {
            return Vec::new();
        };
        let mut packets = Vec::new();
        for traf in &moof.traf {
            let Some(track) = self.ids.iter().position(|&id| id == traf.tfhd.track_id) else {
                continue;
            };
            let rate = self.tracks[track].sample_rate;
            let mut time = traf.tfdt.as_ref().map_or(0, |t| t.base_media_decode_time);
            for trun in &traf.trun {
                let offset = usize::try_from(trun.data_offset.unwrap_or(0)).unwrap_or(0);
                let start = offset.saturating_sub(moof_size + 8);
                let run = Run { track, rate, start };
                run.read(trun.samples.iter(), data, &mut time, &mut packets);
            }
        }
        packets.sort_by_key(|p| p.pts);
        packets
    }
}

pub(super) struct Run {
    pub track: usize,
    pub rate: u32,
    pub start: usize,
}

impl Run {
    pub fn read(
        &self,
        entries: impl Iterator<Item = TrunEntry>,
        data: &[u8],
        time: &mut u64,
        packets: &mut Vec<AudioPacket>,
    ) {
        let mut at = self.start;
        for entry in entries {
            let size = entry.size.unwrap_or(0) as usize;
            let seconds = *time as f64 / f64::from(self.rate);
            let frame = data.get(at..at.saturating_add(size));
            let (Some(frame), Ok(pts)) = (frame, Duration::try_from_secs_f64(seconds)) else {
                return;
            };
            // A run may claim billions of empty samples.
            if frame.is_empty() {
                return;
            }
            packets.push(AudioPacket {
                track: self.track,
                pts,
                data: frame.to_vec(),
            });
            at += size;
            *time = time.saturating_add(u64::from(entry.duration.unwrap_or(0)));
        }
    }
}

/// Length of the video track, which is the first one.
pub fn video_duration(mut input: impl Read) -> Result<Duration> {
    let mut end = 0;
    while let Ok(Some(atom)) = next_atom(&mut input) {
        if let Any::Moof(moof) = atom {
            end = end.max(video_end(&moof));
        }
    }
    let length = Duration::from_secs(end) / VIDEO_TIMESCALE;
    if length.is_zero() {
        return Err(invalid());
    }
    Ok(length)
}

fn video_end(moof: &Moof) -> u64 {
    let video = moof.traf.iter().filter(|traf| traf.tfhd.track_id == 1);
    video
        .map(|traf| {
            let start = traf.tfdt.as_ref().map_or(0, |t| t.base_media_decode_time);
            let samples = traf.trun.iter().flat_map(|trun| trun.samples.iter());
            samples
                .map(|s| u64::from(s.duration.unwrap_or(0)))
                .fold(start, u64::saturating_add)
        })
        .max()
        .unwrap_or(0)
}

fn next_atom(input: &mut impl Read) -> Result<Option<Any>> {
    <Option<Any>>::read_from(input).map_err(|_| invalid())
}

fn encoded_size(moof: &Moof) -> Result<usize> {
    let mut out = Vec::new();
    mp4_atom::Encode::encode(moof, &mut out).map_err(|_| invalid())?;
    Ok(out.len())
}

fn audio_tracks(moov: &Moov) -> (Vec<u32>, Vec<AudioConfig>) {
    moov.trak.iter().filter_map(audio_config).unzip()
}

fn audio_config(trak: &Trak) -> Option<(u32, AudioConfig)> {
    let Some(Codec::Mp4a(mp4a)) = trak.mdia.minf.stbl.stsd.codecs.first() else {
        return None;
    };
    let sample_rate = trak.mdia.mdhd.timescale;
    if !(8_000..=96_000).contains(&sample_rate) {
        return None;
    }
    let config = AudioConfig {
        sample_rate,
        channels: mp4a.audio.channel_count,
        name: trak.mdia.hdlr.name.clone(),
    };
    Some((trak.tkhd.track_id, config))
}

fn invalid() -> RecordError {
    RecordError::Backend("the video file is not a Ferroshot recording".into())
}
