//! What every Media Foundation transform here needs: media types, samples and output pulling.

use super::fail::Context;
use crate::{RecordError, Result};
use std::mem::ManuallyDrop;
use std::time::Duration;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Media::MediaFoundation::{
    IMFDXGIBuffer, IMFMediaBuffer, IMFMediaType, IMFSample, IMFTransform,
    MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFT_OUTPUT_DATA_BUFFER,
    MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
};
use windows::core::{GUID, Interface};

pub(super) fn media_type(major: &GUID, subtype: &GUID) -> Result<IMFMediaType> {
    // SAFETY: setting attributes of a new media type.
    unsafe {
        let media = MFCreateMediaType().during("describe a stream")?;
        media
            .SetGUID(&MF_MT_MAJOR_TYPE, major)
            .during("describe a stream")?;
        media
            .SetGUID(&MF_MT_SUBTYPE, subtype)
            .during("describe a stream")?;
        Ok(media)
    }
}

/// Media Foundation time, in units of 100 ns.
pub(super) fn ticks(time: Duration) -> i64 {
    (time.as_nanos() / 100) as i64
}

pub(super) fn from_ticks(ticks: i64) -> Duration {
    Duration::from_nanos(ticks.max(0) as u64 * 100)
}

/// A system memory sample of `length` bytes that `fill` writes.
pub(super) fn memory_sample(length: usize, fill: impl FnOnce(&mut [u8])) -> Result<IMFSample> {
    // SAFETY: the buffer is locked while the slice exists and holds `length` bytes.
    unsafe {
        let buffer = MFCreateMemoryBuffer(length as u32).during("allocate a buffer")?;
        let mut data = std::ptr::null_mut();
        buffer.Lock(&mut data, None, None).during("fill a buffer")?;
        fill(std::slice::from_raw_parts_mut(data, length));
        buffer.Unlock().during("fill a buffer")?;
        buffer
            .SetCurrentLength(length as u32)
            .during("fill a buffer")?;
        sample_of(&buffer)
    }
}

pub(super) fn sample_of(buffer: &IMFMediaBuffer) -> Result<IMFSample> {
    // SAFETY: adding a buffer to a new sample.
    unsafe {
        let sample = MFCreateSample().during("allocate a sample")?;
        sample.AddBuffer(buffer).during("allocate a sample")?;
        Ok(sample)
    }
}

pub(super) fn sample_bytes(sample: &IMFSample) -> Result<Vec<u8>> {
    // SAFETY: the buffer is locked while the slice exists.
    unsafe {
        let buffer = sample
            .ConvertToContiguousBuffer()
            .during("read the encoder output")?;
        let (mut data, mut length) = (std::ptr::null_mut(), 0);
        buffer
            .Lock(&mut data, None, Some(&mut length))
            .during("read the encoder output")?;
        let bytes = std::slice::from_raw_parts(data, length as usize).to_vec();
        buffer.Unlock().during("read the encoder output")?;
        Ok(bytes)
    }
}

/// The texture behind a sample of a Direct3D aware transform, and its slice of the array.
pub(super) fn texture_of(sample: &IMFSample) -> Result<(ID3D11Texture2D, u32)> {
    // SAFETY: such samples hold one DXGI buffer.
    unsafe {
        let buffer: IMFDXGIBuffer = sample
            .GetBufferByIndex(0)
            .and_then(|buffer| buffer.cast())
            .during("use a video frame on the graphics card")?;
        let mut texture: Option<ID3D11Texture2D> = None;
        buffer
            .GetResource(&ID3D11Texture2D::IID, (&raw mut texture).cast())
            .during("use a video frame")?;
        let slice = buffer.GetSubresourceIndex().during("use a video frame")?;
        let texture = texture.ok_or_else(|| RecordError::Backend("no texture".into()))?;
        Ok((texture, slice))
    }
}

pub(super) enum Output {
    Sample(IMFSample),
    NeedsInput,
    /// The output type has to be set again.
    FormatChanged,
}

/// One `ProcessOutput` call, allocating the sample if the transform does not.
pub(super) fn pull(transform: &IMFTransform) -> Result<Output> {
    // SAFETY: stream 0 is the only output of the transforms used here.
    let info = unsafe { transform.GetOutputStreamInfo(0) }.during("ask the encoder")?;
    let provides = info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;
    let sample = (!provides)
        .then(|| memory_sample(info.cbSize as usize, |_| {}))
        .transpose()?;
    if let Some(sample) = &sample {
        // The buffer is empty until the transform writes it.
        // SAFETY: the sample has one buffer.
        unsafe {
            sample
                .GetBufferByIndex(0)
                .and_then(|b| b.SetCurrentLength(0))
        }
        .during("prepare a buffer")?;
    }
    let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
        pSample: ManuallyDrop::new(sample),
        ..MFT_OUTPUT_DATA_BUFFER::default()
    }];
    let mut status = 0;
    // SAFETY: one output buffer for the one output stream.
    let result = unsafe { transform.ProcessOutput(0, &mut buffers, &mut status) };
    let [buffer] = buffers;
    let sample = ManuallyDrop::into_inner(buffer.pSample);
    drop(ManuallyDrop::into_inner(buffer.pEvents));
    match result {
        Ok(()) => sample
            .map(Output::Sample)
            .ok_or_else(|| RecordError::Backend("the encoder returned nothing".into())),
        Err(err) if err.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(Output::NeedsInput),
        Err(err) if err.code() == MF_E_TRANSFORM_STREAM_CHANGE => Ok(Output::FormatChanged),
        Err(err) => Err(err).during("encode"),
    }
}
