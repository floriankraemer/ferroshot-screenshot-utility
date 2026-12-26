//! The AAC-LC encoder of Windows.

use super::super::fail::Context;
use super::super::mft::{self, Output};
use crate::audio::{CHANNELS, SAMPLE_RATE};
use crate::{RecordError, Result};
use std::time::Duration;
use windows::Win32::Media::MediaFoundation::{
    AACMFTEncoder, IMFMediaType, IMFTransform, MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
    MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
    MFAudioFormat_AAC, MFAudioFormat_PCM, MFMediaType_Audio, MFT_MESSAGE_COMMAND_DRAIN,
    MFT_MESSAGE_NOTIFY_END_OF_STREAM,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::GUID;

/// 192 kbit/s.
const BYTES_PER_SECOND: u32 = 24_000;

/// Encodes one track. `write` receives raw AAC frames with their recording time. The encoder drops
/// its own priming, so the decoded audio lines up with `samples`.
pub(super) struct Aac {
    transform: IMFTransform,
    fed_frames: u64,
}

impl Aac {
    pub(super) fn new() -> Result<Self> {
        // SAFETY: the class is the in-process AAC encoder; stream 0 is its only stream.
        unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&AACMFTEncoder, None, CLSCTX_INPROC_SERVER)
                    .during("start the audio encoder")?;
            let input = audio_type(&MFAudioFormat_PCM)?;
            transform
                .SetInputType(0, &input, 0)
                .during("set up the audio encoder")?;
            let output = audio_type(&MFAudioFormat_AAC)?;
            output
                .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, BYTES_PER_SECOND)
                .during("set up the audio encoder")?;
            transform
                .SetOutputType(0, &output, 0)
                .during("set up the audio encoder")?;
            Ok(Self {
                transform,
                fed_frames: 0,
            })
        }
    }

    /// `samples` are interleaved and continue where the previous call ended.
    pub(super) fn encode(
        &mut self,
        samples: &[f32],
        write: impl FnMut(&[u8], Duration) -> Result<()>,
    ) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        let sample = mft::memory_sample(samples.len() * 2, |out| {
            for (out, value) in out.as_chunks_mut::<2>().0.iter_mut().zip(samples) {
                let value = (value.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
                *out = value.to_le_bytes();
            }
        })?;
        let frames = (samples.len() / CHANNELS) as u64;
        let time = |frames: u64| Duration::from_secs_f64(frames as f64 / f64::from(SAMPLE_RATE));
        // SAFETY: the sample holds PCM in the input format.
        unsafe {
            sample
                .SetSampleTime(mft::ticks(time(self.fed_frames)))
                .during("encode audio")?;
            sample
                .SetSampleDuration(mft::ticks(time(frames)))
                .during("encode audio")?;
            self.transform
                .ProcessInput(0, &sample, 0)
                .during("encode audio")?;
        }
        self.fed_frames += frames;
        self.collect(write)
    }

    pub(super) fn drain(&mut self, write: impl FnMut(&[u8], Duration) -> Result<()>) -> Result<()> {
        // SAFETY: messages without parameters.
        unsafe {
            self.transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)
                .during("finish the audio")?;
            self.transform
                .ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)
                .during("finish the audio")?;
        }
        self.collect(write)
    }

    fn collect(&mut self, mut write: impl FnMut(&[u8], Duration) -> Result<()>) -> Result<()> {
        loop {
            match mft::pull(&self.transform)? {
                Output::Sample(sample) => {
                    // SAFETY: a plain getter.
                    let time = unsafe { sample.GetSampleTime() }.during("encode audio")?;
                    write(&mft::sample_bytes(&sample)?, mft::from_ticks(time))?;
                }
                Output::NeedsInput => return Ok(()),
                Output::FormatChanged => {
                    return Err(RecordError::Backend("the audio format changed".into()));
                }
            }
        }
    }
}

fn audio_type(subtype: &GUID) -> Result<IMFMediaType> {
    let media = mft::media_type(&MFMediaType_Audio, subtype)?;
    let numbers = [
        (&MF_MT_AUDIO_BITS_PER_SAMPLE, 16),
        (&MF_MT_AUDIO_SAMPLES_PER_SECOND, SAMPLE_RATE),
        (&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS as u32),
    ];
    for (key, value) in numbers {
        // SAFETY: setting attributes of a new media type.
        unsafe { media.SetUINT32(key, value) }.during("describe the audio")?;
    }
    Ok(media)
}

#[cfg(test)]
mod tests {
    use super::super::super::com::ComGuard;
    use super::*;

    /// A priming frame would be one more than the samples fill, and would delay all of the audio.
    #[test]
    fn no_priming_is_put_in_front() {
        let _com = ComGuard::new().unwrap();
        let mut encoder = Aac::new().unwrap();
        let mut stamps = Vec::new();
        let mut take = |_: &[u8], at: Duration| {
            stamps.push(at);
            Ok(())
        };
        encoder
            .encode(&[0.1; 48_000 * CHANNELS], &mut take)
            .unwrap();
        encoder.drain(&mut take).unwrap();
        assert_eq!(stamps.first(), Some(&Duration::ZERO));
        assert_eq!(stamps.len(), 48_000_usize.div_ceil(1024));
    }
}
