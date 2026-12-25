//! What goes into an encoder and what comes out.

use super::super::fail::Context;
use super::super::mft;
use super::settings;
use crate::Result;
use std::time::Duration;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Media::MediaFoundation::{
    IMFSample, IMFTransform, MFSampleExtension_CleanPoint,
};

/// One Annex B access unit.
pub(crate) struct Packet {
    pub data: Vec<u8>,
    pub pts: Duration,
    pub keyframe: bool,
}

/// The NV12 texture that the next frame is converted into.
pub(crate) struct Input {
    pub texture: ID3D11Texture2D,
    pub slice: u32,
    /// The hardware encoder reads the texture through this sample.
    pub(super) sample: Option<IMFSample>,
}

pub(super) fn packet(transform: &IMFTransform, sample: &IMFSample) -> Result<Packet> {
    // SAFETY: reading attributes of an output sample.
    let (time, keyframe) = unsafe {
        let time = sample.GetSampleTime().during("read the encoder output")?;
        let keyframe = sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
        (time, keyframe)
    };
    let mut data = Vec::new();
    if keyframe {
        // Some encoders send SPS and PPS only with the format, not in the stream.
        data = settings::sequence_header(transform);
    }
    data.extend(mft::sample_bytes(sample)?);
    Ok(Packet {
        data,
        pts: mft::from_ticks(time),
        keyframe,
    })
}
