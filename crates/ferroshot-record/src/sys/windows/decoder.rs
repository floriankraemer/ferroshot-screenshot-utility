//! Reads the frames of a recording back as GPU textures, with the Media Foundation source reader.

use super::d3d::Gpu;
use super::fail::Context;
use super::mft;
use crate::{RecordError, Result};
use std::path::Path;
use std::time::Duration;
use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFSample, IMFSourceReader, MF_SOURCE_READER_ALL_STREAMS,
    MF_SOURCE_READER_D3D_MANAGER, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READERF_ENDOFSTREAM, MFCreateAttributes, MFCreateSourceReaderFromURL,
    MFMediaType_Video, MFVideoFormat_NV12,
};
use windows::core::HSTRING;

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

pub(super) struct Decoded {
    pub pts: Duration,
    /// Holds the texture until the decoder may reuse it.
    pub sample: IMFSample,
}

pub(super) struct Decoder {
    reader: IMFSourceReader,
}

impl Decoder {
    pub(super) fn open(gpu: &Gpu, path: &Path) -> Result<Self> {
        let mut attributes: Option<IMFAttributes> = None;
        // SAFETY: the reader is set up to decode its video stream into NV12 textures.
        unsafe {
            MFCreateAttributes(&mut attributes, 1).during("open the video")?;
            let attributes =
                attributes.ok_or_else(|| RecordError::Backend("no attributes".into()))?;
            attributes
                .SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, &gpu.manager)
                .during("open the video")?;
            let url = HSTRING::from(path.as_os_str());
            let reader = MFCreateSourceReaderFromURL(&url, &attributes).during("open the video")?;
            reader
                .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                .during("open the video")?;
            reader
                .SetStreamSelection(VIDEO, true)
                .during("open the video")?;
            let format = mft::media_type(&MFMediaType_Video, &MFVideoFormat_NV12)?;
            reader
                .SetCurrentMediaType(VIDEO, None, &format)
                .during("decode the video")?;
            Ok(Self { reader })
        }
    }

    /// `None` at the end of the video.
    pub(super) fn read(&mut self) -> Result<Option<Decoded>> {
        loop {
            let (mut flags, mut time, mut sample) = (0, 0, None);
            // SAFETY: a synchronous read with valid out pointers.
            unsafe {
                self.reader.ReadSample(
                    VIDEO,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut time),
                    Some(&mut sample),
                )
            }
            .during("decode the video")?;
            if let Some(sample) = sample {
                let pts = mft::from_ticks(time);
                return Ok(Some(Decoded { pts, sample }));
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(None);
            }
        }
    }
}
