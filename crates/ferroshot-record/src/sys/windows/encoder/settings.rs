//! Stream formats and codec options shared by both encoders.

use super::super::fail::Context;
use super::super::mft;
use crate::Result;
use std::time::Duration;
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonMeanBitRate, CODECAPI_AVEncCommonRateControlMode,
    CODECAPI_AVEncMPVDefaultBPictureCount, CODECAPI_AVEncMPVGOPSize,
    CODECAPI_AVEncVideoForceKeyFrame, CODECAPI_AVLowLatencyMode, ICodecAPI, IMFMediaType,
    IMFTransform, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
    MF_MT_MPEG_SEQUENCE_HEADER, MF_MT_MPEG2_PROFILE, MF_MT_TRANSFER_FUNCTION,
    MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX, MFMediaType_Video,
    MFNominalRange_16_235, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_START_OF_STREAM,
    MFVideoFormat_H264, MFVideoFormat_NV12, MFVideoInterlace_Progressive, MFVideoPrimaries_BT709,
    MFVideoTransFunc_709, MFVideoTransferMatrix_BT709,
    eAVEncCommonRateControlMode_UnconstrainedVBR, eAVEncH264VProfile_High,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, Interface};

const KEYFRAME_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Config {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Config {
    /// About 12 Mbit/s for 1080p60: screen content is mostly still and needs little.
    fn bitrate(self) -> u32 {
        let pixels = u64::from(self.width) * u64::from(self.height) * u64::from(self.fps);
        (pixels / 10).clamp(2_000_000, 60_000_000) as u32
    }
}

/// Sets both stream types and the codec options, then starts streaming. The output type has to be
/// set before the input type.
pub(super) fn configure(transform: &IMFTransform, config: Config) -> Result<()> {
    set_options(transform, config);
    let output = video_type(&MFVideoFormat_H264, config)?;
    // SAFETY: attributes of a media type; stream 0 is the only one.
    unsafe {
        output
            .SetUINT32(&MF_MT_AVG_BITRATE, config.bitrate())
            .during("set the bitrate")?;
        output
            .SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)
            .during("set the profile")?;
        transform
            .SetOutputType(0, &output, 0)
            .during("set up the encoder")?;
        let input = video_type(&MFVideoFormat_NV12, config)?;
        transform
            .SetInputType(0, &input, 0)
            .during("set up the encoder")?;
        transform
            .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
            .during("start the encoder")?;
        transform
            .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
            .during("start the encoder")
    }
}

pub(super) fn video_type(subtype: &GUID, config: Config) -> Result<IMFMediaType> {
    let media = mft::media_type(&MFMediaType_Video, subtype)?;
    let pair = |high: u32, low: u32| (u64::from(high) << 32) | u64::from(low);
    let numbers = [
        (&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0),
        (&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0),
        (&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0),
        (&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0),
        (&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0),
    ];
    // SAFETY: setting attributes of a new media type.
    unsafe {
        media
            .SetUINT64(&MF_MT_FRAME_SIZE, pair(config.width, config.height))
            .during("describe the video")?;
        media
            .SetUINT64(&MF_MT_FRAME_RATE, pair(config.fps, 1))
            .during("describe the video")?;
        for (key, value) in numbers {
            media
                .SetUINT32(key, value as u32)
                .during("describe the video")?;
        }
    }
    Ok(media)
}

/// Encoders differ in what they accept; each option is a preference that the stream is valid
/// without.
fn set_options(transform: &IMFTransform, config: Config) {
    let Ok(codec) = transform.cast::<ICodecAPI>() else {
        return;
    };
    let options = [
        (
            &CODECAPI_AVEncCommonRateControlMode,
            VARIANT::from(eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32),
        ),
        (
            &CODECAPI_AVEncCommonMeanBitRate,
            VARIANT::from(config.bitrate()),
        ),
        (&CODECAPI_AVEncMPVGOPSize, VARIANT::from(config.fps * 2)),
        (&CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32)),
        (&CODECAPI_AVLowLatencyMode, VARIANT::from(true)),
    ];
    for (key, value) in options {
        // SAFETY: the variant matches the type of the option.
        let _ = unsafe { codec.SetValue(key, &value) };
    }
}

/// Asks for a keyframe every two seconds of recording time. The group size alone counts frames,
/// and a still screen produces few of them.
#[derive(Default)]
pub(super) struct Keyframes {
    last: Option<Duration>,
}

impl Keyframes {
    pub(super) fn request(&mut self, transform: &IMFTransform, pts: Duration) {
        if self.last.is_some_and(|last| pts < last + KEYFRAME_INTERVAL) {
            return;
        }
        self.last = Some(pts);
        if let Ok(codec) = transform.cast::<ICodecAPI>() {
            // SAFETY: the option takes a 32-bit number.
            let _ =
                unsafe { codec.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32)) };
        }
    }
}

/// SPS and PPS of the output format, empty when the encoder does not publish them.
pub(super) fn sequence_header(transform: &IMFTransform) -> Vec<u8> {
    // SAFETY: reading a blob attribute into a buffer of its size.
    unsafe {
        let Ok(media) = transform.GetOutputCurrentType(0) else {
            return Vec::new();
        };
        let size = media.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER).unwrap_or(0);
        let mut header = vec![0; size as usize];
        if size > 0
            && media
                .GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, None)
                .is_err()
        {
            header.clear();
        }
        header
    }
}
