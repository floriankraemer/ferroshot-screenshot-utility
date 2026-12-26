//! One WASAPI capture stream in shared mode. Windows converts to 48 kHz stereo `f32`.

use super::super::clock;
use super::super::fail::Context;
use super::devices;
use crate::Result;
use crate::audio::{CHANNELS, SAMPLE_RATE};
use std::time::Duration;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient, IMMDevice,
    IMMEndpoint, WAVEFORMATEX, eRender,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::core::Interface;

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
/// Buffer of one second, in units of 100 ns, so that a busy machine loses nothing.
const BUFFER: i64 = 10_000_000;

pub(super) struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

impl Stream {
    pub(super) fn open(id: &str) -> Result<Self> {
        let device = devices::by_id(id)?;
        let loopback = if is_output(&device)? {
            AUDCLNT_STREAMFLAGS_LOOPBACK
        } else {
            0
        };
        let block = (CHANNELS * size_of::<f32>()) as u16;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: CHANNELS as u16,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * u32::from(block),
            nBlockAlign: block,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let flags =
            loopback | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        // SAFETY: standard shared-mode set-up; `format` outlives the call.
        unsafe {
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .during("open the audio device")?;
            client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER, 0, &format, None)
                .during("open the audio device")?;
            let capture = client.GetService().during("open the audio device")?;
            client.Start().during("start the audio device")?;
            Ok(Self { client, capture })
        }
    }

    /// Passes every waiting packet with the clock value of its first sample. Loopback devices
    /// deliver nothing while the computer is silent.
    pub(super) fn read(&self, mut take: impl FnMut(Duration, &[f32])) -> Result<()> {
        let mut silence = Vec::new();
        loop {
            // SAFETY: `data` is valid for `frames` frames until ReleaseBuffer.
            unsafe {
                if self.capture.GetNextPacketSize().during("read audio")? == 0 {
                    return Ok(());
                }
                let (mut data, mut frames, mut flags, mut stamp) = (std::ptr::null_mut(), 0, 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut stamp))
                    .during("read audio")?;
                let length = frames as usize * CHANNELS;
                let samples = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    silence.resize(length, 0.0);
                    &silence[..]
                } else {
                    std::slice::from_raw_parts(data.cast::<f32>(), length)
                };
                let at = if flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 != 0 {
                    clock::now()
                } else {
                    Duration::from_nanos(stamp * 100)
                };
                take(at, samples);
                self.capture.ReleaseBuffer(frames).during("read audio")?;
            }
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: stopping a stream that may already be gone.
        let _ = unsafe { self.client.Stop() };
    }
}

fn is_output(device: &IMMDevice) -> Result<bool> {
    let endpoint: IMMEndpoint = device.cast().during("open the audio device")?;
    // SAFETY: a plain getter.
    let flow = unsafe { endpoint.GetDataFlow() }.during("open the audio device")?;
    Ok(flow == eRender)
}
