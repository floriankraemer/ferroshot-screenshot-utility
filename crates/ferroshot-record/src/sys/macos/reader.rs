//! AVAssetReader: the decoded video frames of a recording and its encoded audio samples.

use super::clock;
use super::objc::{self, SendRef};
use crate::{RecordError, Result};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2_av_foundation::{
    AVAsset, AVAssetReader, AVAssetReaderStatus, AVAssetReaderTrackOutput, AVAssetTrack,
    AVMediaType, AVMediaTypeAudio, AVMediaTypeVideo, AVURLAsset,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMFormatDescription, CMSampleBuffer};
use objc2_core_video::{
    CVPixelBuffer, kCVPixelBufferIOSurfacePropertiesKey, kCVPixelBufferPixelFormatTypeKey,
    kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSArray, NSError, NSURL};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

pub struct VideoTrack(Retained<AVAssetReaderTrackOutput>);

/// A decoded frame and its time.
pub type Frame = (Duration, CFRetained<CVPixelBuffer>);

impl VideoTrack {
    pub fn next(&mut self) -> Option<Frame> {
        loop {
            // SAFETY: the reader is reading; `None` ends the track.
            let sample = unsafe { self.0.copyNextSampleBuffer() }?;
            // Marker buffers carry no image.
            // SAFETY: plain reads of a live sample buffer.
            let (time, buffer) =
                unsafe { (sample.presentation_time_stamp(), sample.image_buffer()) };
            if let Some(buffer) = buffer {
                return Some((clock::duration(time), buffer));
            }
        }
    }
}

pub struct AudioTrack {
    output: Retained<AVAssetReaderTrackOutput>,
    pub format: CFRetained<CMFormatDescription>,
    /// Read ahead for the format.
    first: Option<Retained<CMSampleBuffer>>,
}

impl AudioTrack {
    fn open(output: Retained<AVAssetReaderTrackOutput>) -> Option<Self> {
        loop {
            // SAFETY: the reader is reading; `None` ends the track.
            let sample = unsafe { output.copyNextSampleBuffer() }?;
            // SAFETY: a plain read of a live sample buffer.
            if let Some(format) = unsafe { sample.format_description() } {
                return Some(Self {
                    output,
                    format,
                    first: Some(sample),
                });
            }
        }
    }

    pub fn next(&mut self) -> Option<Retained<CMSampleBuffer>> {
        // SAFETY: as in `open`.
        self.first
            .take()
            .or_else(|| unsafe { self.output.copyNextSampleBuffer() })
    }
}

pub struct Reader {
    reader: Retained<AVAssetReader>,
    pub video: VideoTrack,
    pub audio: Vec<AudioTrack>,
    pub duration: Duration,
}

impl Reader {
    pub fn open(path: &Path) -> Result<Self> {
        let url = NSURL::from_file_path(path)
            .ok_or_else(|| RecordError::Io("the video path is not valid".into()))?;
        // SAFETY: an asset for a file URL without options.
        let asset = unsafe { AVURLAsset::URLAssetWithURL_options(&url, None) };
        // SAFETY: constants of AVFoundation.
        let (video, audio) = unsafe { (AVMediaTypeVideo, AVMediaTypeAudio) };
        let missing = || objc::backend("AVFoundation is missing a constant");
        let video = tracks(&asset, video.ok_or_else(missing)?)?;
        let audio = tracks(&asset, audio.ok_or_else(missing)?)?;
        // SAFETY: a new reader for the asset.
        let reader = unsafe { AVAssetReader::assetReaderWithAsset_error(&asset) }
            .map_err(|e| objc::ns_error("cannot read the video", &e))?;
        let video = video
            .firstObject()
            .ok_or_else(|| RecordError::Io("the file has no video".into()))?;
        // SAFETY: a plain property read.
        let duration = clock::duration(unsafe { video.timeRange() }.duration);
        let video = VideoTrack(output(&reader, &video, Some(bgra()))?);
        let audio = audio
            .iter()
            .map(|track| output(&reader, &track, None))
            .collect::<Result<Vec<_>>>()?;
        // SAFETY: all outputs are added.
        if !unsafe { reader.startReading() } {
            return Err(objc::backend("cannot decode the video"));
        }
        Ok(Self {
            reader,
            video,
            audio: audio.into_iter().filter_map(AudioTrack::open).collect(),
            duration,
        })
    }

    /// Tells a track that ended from one that broke.
    pub fn check(&self) -> Result<()> {
        // SAFETY: plain property reads.
        unsafe {
            if self.reader.status() != AVAssetReaderStatus::Failed {
                return Ok(());
            }
            Err(match self.reader.error() {
                Some(error) => objc::ns_error("cannot decode the video", &error),
                None => objc::backend("cannot decode the video"),
            })
        }
    }
}

fn tracks(asset: &AVAsset, media: &AVMediaType) -> Result<Retained<NSArray<AVAssetTrack>>> {
    let (sender, receiver) = mpsc::channel();
    let handler = RcBlock::new(
        move |tracks: *mut NSArray<AVAssetTrack>, _error: *mut NSError| {
            // SAFETY: the framework passes a valid array or nil.
            let tracks = unsafe { Retained::retain(tracks) };
            let _ = sender.send(tracks.map(SendRef));
        },
    );
    // SAFETY: the handler is copied by the framework.
    unsafe { asset.loadTracksWithMediaType_completionHandler(media, &handler) };
    objc::wait(&receiver, "reading the video")?
        .map(SendRef::into_inner)
        .ok_or_else(|| RecordError::Io("cannot open the video".into()))
}

fn output(
    reader: &AVAssetReader,
    track: &AVAssetTrack,
    settings: Option<objc::Settings>,
) -> Result<Retained<AVAssetReaderTrackOutput>> {
    // SAFETY: a track of the reader's asset; nil settings pass the samples through.
    unsafe {
        let output = AVAssetReaderTrackOutput::assetReaderTrackOutputWithTrack_outputSettings(
            track,
            settings.as_deref(),
        );
        output.setAlwaysCopiesSampleData(false);
        if !reader.canAddOutput(&output) {
            return Err(objc::backend("cannot decode the video"));
        }
        reader.addOutput(&output);
        Ok(output)
    }
}

fn bgra() -> objc::Settings {
    // SAFETY: constants of CoreVideo.
    unsafe {
        objc::dictionary(&[
            (
                objc::bridged(kCVPixelBufferPixelFormatTypeKey),
                &*objc::number(kCVPixelFormatType_32BGRA.into()),
            ),
            (
                objc::bridged(kCVPixelBufferIOSurfacePropertiesKey),
                &*objc::dictionary(&[]),
            ),
        ])
    }
}
