//! AVAssetWriter: one H.264 video input and any number of audio inputs.

use super::objc::{self, Settings};
use super::{clock, hardware};
use crate::audio::{CHANNELS, SAMPLE_RATE};
use crate::{RecordError, Result};
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_av_foundation::{
    AVAssetWriter, AVAssetWriterInput, AVAssetWriterInputPixelBufferAdaptor, AVAssetWriterStatus,
    AVFileTypeMPEG4, AVMediaType, AVMediaTypeAudio, AVMediaTypeVideo,
    AVVideoAllowFrameReorderingKey, AVVideoAverageBitRateKey, AVVideoCodecKey,
    AVVideoCodecTypeH264, AVVideoColorPrimaries_ITU_R_709_2, AVVideoColorPrimariesKey,
    AVVideoColorPropertiesKey, AVVideoCompressionPropertiesKey, AVVideoEncoderSpecificationKey,
    AVVideoExpectedSourceFrameRateKey, AVVideoHeightKey, AVVideoMaxKeyFrameIntervalDurationKey,
    AVVideoProfileLevelH264HighAutoLevel, AVVideoProfileLevelKey,
    AVVideoTransferFunction_ITU_R_709_2, AVVideoTransferFunctionKey, AVVideoWidthKey,
    AVVideoYCbCrMatrix_ITU_R_709_2, AVVideoYCbCrMatrixKey,
};
use objc2_avf_audio::{AVEncoderBitRateKey, AVFormatIDKey, AVNumberOfChannelsKey, AVSampleRateKey};
use objc2_core_audio_types::kAudioFormatMPEG4AAC;
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMFormatDescription, CMSampleBuffer};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferPool, kCVPixelBufferHeightKey,
    kCVPixelBufferIOSurfacePropertiesKey, kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey,
    kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSDictionary, NSString, NSURL};
use std::path::Path;
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

const AAC_BIT_RATE: i64 = 160_000;

pub struct VideoSpec {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Result of [`hardware::available`] for this size.
    pub hardware: bool,
}

/// What is appended to an audio input.
pub enum AudioFeed<'a> {
    /// PCM, encoded to AAC by the writer.
    Encode,
    /// Already encoded samples of this format, copied as they are.
    Copy(&'a CMFormatDescription),
}

pub struct Writer {
    writer: Retained<AVAssetWriter>,
    video: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    audio: Vec<Retained<AVAssetWriterInput>>,
}

fn constant<T: ?Sized>(value: Option<&'static T>) -> Result<&'static T> {
    value.ok_or_else(|| objc::backend("AVFoundation is missing a constant"))
}

impl Writer {
    /// Replaces `path`. `realtime` is true for live capture, which must never block.
    pub fn create(
        path: &Path,
        video: &VideoSpec,
        audio: &[AudioFeed<'_>],
        realtime: bool,
    ) -> Result<Self> {
        remove_old(path)?;
        let url = NSURL::from_file_path(path)
            .ok_or_else(|| RecordError::Io("the output path is not valid".into()))?;
        // SAFETY: a fresh writer for a file URL and a file type constant.
        let writer = unsafe {
            AVAssetWriter::initWithURL_fileType_error(
                AVAssetWriter::alloc(),
                &url,
                constant(AVFileTypeMPEG4)?,
            )
        }
        .map_err(|e| objc::ns_error("cannot create the video file", &e))?;
        // Fragments keep what was recorded if the process dies.
        // SAFETY: set before writing starts, as required.
        unsafe { writer.setMovieFragmentInterval(clock::cm_time(Duration::from_secs(2))) };
        let video_input = video_input(video, realtime)?;
        let adaptor = adaptor(&video_input, video);
        add(&writer, &video_input)?;
        let audio = audio
            .iter()
            .map(|feed| {
                let input = audio_input(feed, realtime)?;
                add(&writer, &input)?;
                Ok(input)
            })
            .collect::<Result<Vec<_>>>()?;
        let created = Self {
            writer,
            video: video_input,
            adaptor,
            audio,
        };
        // SAFETY: all inputs are added.
        if !unsafe { created.writer.startWriting() } {
            return Err(created.error());
        }
        // SAFETY: writing has started.
        unsafe {
            created
                .writer
                .startSessionAtSourceTime(clock::cm_time(Duration::ZERO))
        };
        Ok(created)
    }

    pub fn video_ready(&self) -> bool {
        // SAFETY: a plain property read.
        unsafe { self.video.isReadyForMoreMediaData() }
    }

    /// A free IOSurface-backed buffer of the video size.
    pub fn pool_buffer(&self) -> Option<CFRetained<CVPixelBuffer>> {
        // SAFETY: a plain property read; the pool exists once writing has started.
        let pool = unsafe { self.adaptor.pixelBufferPool() }?;
        let mut out = std::ptr::null_mut();
        // SAFETY: `out` is a valid out pointer.
        let status =
            unsafe { CVPixelBufferPool::create_pixel_buffer(None, &pool, NonNull::from(&mut out)) };
        let out = NonNull::new(out).filter(|_| status == 0)?;
        // SAFETY: the create function returned a reference we own.
        Some(unsafe { CFRetained::from_raw(out) })
    }

    /// `at` must be later than in the previous call.
    pub fn append_video(&mut self, buffer: &CVPixelBuffer, at: Duration) -> Result<()> {
        // SAFETY: the input is ready, checked by the caller, and the time is increasing.
        let ok = unsafe {
            self.adaptor
                .appendPixelBuffer_withPresentationTime(buffer, clock::cm_time(at))
        };
        if ok { Ok(()) } else { Err(self.error()) }
    }

    pub fn audio_ready(&self, track: usize) -> bool {
        // SAFETY: a plain property read.
        self.audio
            .get(track)
            .is_some_and(|input| unsafe { input.isReadyForMoreMediaData() })
    }

    pub fn append_audio(&mut self, track: usize, sample: &CMSampleBuffer) -> Result<()> {
        let Some(input) = self.audio.get(track) else {
            return Ok(());
        };
        // SAFETY: the input is ready, checked by the caller.
        let ok = unsafe { input.appendSampleBuffer(sample) };
        if ok { Ok(()) } else { Err(self.error()) }
    }

    pub fn end_video(&mut self) {
        // SAFETY: called once, after the last append.
        unsafe { self.video.markAsFinished() };
    }

    pub fn end_audio(&mut self, track: usize) {
        if let Some(input) = self.audio.get(track) {
            // SAFETY: called once, after the last append.
            unsafe { input.markAsFinished() };
        }
    }

    /// Ends the file at `duration` and waits until it is written. The inputs must not be marked
    /// finished yet if `mark` is true.
    pub fn finish(mut self, duration: Duration, mark: bool) -> Result<()> {
        // SAFETY: a plain property read.
        if unsafe { self.writer.status() } != AVAssetWriterStatus::Writing {
            return Err(self.error());
        }
        if mark {
            self.end_video();
            (0..self.audio.len()).for_each(|track| self.end_audio(track));
        }
        let (sender, receiver) = mpsc::channel();
        let handler = block2::RcBlock::new(move || {
            let _ = sender.send(());
        });
        // SAFETY: the writer is writing and the handler is copied by the framework.
        unsafe {
            self.writer.endSessionAtSourceTime(clock::cm_time(duration));
            self.writer.finishWritingWithCompletionHandler(&handler);
        }
        objc::wait(&receiver, "finishing the video file")?;
        // SAFETY: a plain property read.
        if unsafe { self.writer.status() } == AVAssetWriterStatus::Completed {
            return Ok(());
        }
        Err(self.error())
    }

    pub fn error(&self) -> RecordError {
        // SAFETY: a plain property read.
        match unsafe { self.writer.error() } {
            Some(error) => objc::ns_error("cannot write the video", &error),
            None => objc::backend("cannot write the video"),
        }
    }

    pub fn failed(&self) -> bool {
        // SAFETY: a plain property read.
        unsafe { self.writer.status() == AVAssetWriterStatus::Failed }
    }
}

fn remove_old(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn add(writer: &AVAssetWriter, input: &AVAssetWriterInput) -> Result<()> {
    // SAFETY: checks and adds a fresh input before writing starts.
    unsafe {
        if !writer.canAddInput(input) {
            return Err(objc::backend("the encoder rejects these settings"));
        }
        writer.addInput(input);
    }
    Ok(())
}

fn input(
    media: &AVMediaType,
    settings: Option<&NSDictionary<NSString, AnyObject>>,
    hint: Option<&CMFormatDescription>,
    realtime: bool,
) -> Retained<AVAssetWriterInput> {
    // SAFETY: the settings are built for this media type, or absent with a format hint.
    unsafe {
        let input =
            AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings_sourceFormatHint(
                media, settings, hint,
            );
        input.setExpectsMediaDataInRealTime(realtime);
        input
    }
}

fn video_input(video: &VideoSpec, realtime: bool) -> Result<Retained<AVAssetWriterInput>> {
    // SAFETY: a constant of AVFoundation.
    let media = constant(unsafe { AVMediaTypeVideo })?;
    let settings = video_settings(video)?;
    Ok(input(media, Some(&settings), None, realtime))
}

fn video_settings(video: &VideoSpec) -> Result<Settings> {
    // About 0.1 bits per pixel, which keeps text sharp.
    let bit_rate = i64::from(video.width) * i64::from(video.height) * i64::from(video.fps) / 10;
    // SAFETY: constants of AVFoundation, all present since macOS 10.13.
    unsafe {
        let compression = objc::dictionary(&[
            (
                constant(AVVideoAverageBitRateKey)?,
                &*objc::number(bit_rate),
            ),
            // No B-frames: decode order equals presentation order.
            (
                constant(AVVideoAllowFrameReorderingKey)?,
                &*objc::flag(false),
            ),
            (
                constant(AVVideoExpectedSourceFrameRateKey)?,
                &*objc::number(video.fps.into()),
            ),
            (
                constant(AVVideoMaxKeyFrameIntervalDurationKey)?,
                &*objc::number(2),
            ),
            (
                constant(AVVideoProfileLevelKey)?,
                constant(AVVideoProfileLevelH264HighAutoLevel)?,
            ),
        ]);
        let colour = objc::dictionary(&[
            (
                constant(AVVideoColorPrimariesKey)?,
                constant(AVVideoColorPrimaries_ITU_R_709_2)?,
            ),
            (
                constant(AVVideoTransferFunctionKey)?,
                constant(AVVideoTransferFunction_ITU_R_709_2)?,
            ),
            (
                constant(AVVideoYCbCrMatrixKey)?,
                constant(AVVideoYCbCrMatrix_ITU_R_709_2)?,
            ),
        ]);
        let width = objc::number(video.width.into());
        let height = objc::number(video.height.into());
        let mut entries: Vec<(&NSString, &AnyObject)> = vec![
            (constant(AVVideoCodecKey)?, constant(AVVideoCodecTypeH264)?),
            (constant(AVVideoWidthKey)?, &width),
            (constant(AVVideoHeightKey)?, &height),
            (constant(AVVideoCompressionPropertiesKey)?, &compression),
            (constant(AVVideoColorPropertiesKey)?, &colour),
        ];
        let require = objc::dictionary(&[(
            &NSString::from_str(hardware::REQUIRE_HARDWARE),
            &*objc::flag(true),
        )]);
        if video.hardware {
            entries.push((constant(AVVideoEncoderSpecificationKey)?, &require));
        }
        Ok(objc::dictionary(&entries))
    }
}

fn adaptor(
    input: &AVAssetWriterInput,
    video: &VideoSpec,
) -> Retained<AVAssetWriterInputPixelBufferAdaptor> {
    // SAFETY: constants of CoreVideo.
    let attributes = unsafe {
        objc::dictionary(&[
            (
                objc::bridged(kCVPixelBufferPixelFormatTypeKey),
                &*objc::number(kCVPixelFormatType_32BGRA.into()),
            ),
            (
                objc::bridged(kCVPixelBufferWidthKey),
                &*objc::number(video.width.into()),
            ),
            (
                objc::bridged(kCVPixelBufferHeightKey),
                &*objc::number(video.height.into()),
            ),
            // An empty dictionary asks for IOSurface backing with default properties.
            (
                objc::bridged(kCVPixelBufferIOSurfacePropertiesKey),
                &*objc::dictionary(&[]),
            ),
        ])
    };
    // SAFETY: the input is new and the attributes are pixel buffer attributes.
    unsafe {
        AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(
            input,
            Some(&attributes),
        )
    }
}

fn audio_input(feed: &AudioFeed<'_>, realtime: bool) -> Result<Retained<AVAssetWriterInput>> {
    // SAFETY: a constant of AVFoundation.
    let media = constant(unsafe { AVMediaTypeAudio })?;
    match feed {
        AudioFeed::Copy(format) => Ok(input(media, None, Some(format), realtime)),
        AudioFeed::Encode => {
            let settings = aac_settings()?;
            Ok(input(media, Some(&settings), None, realtime))
        }
    }
}

fn aac_settings() -> Result<Settings> {
    // SAFETY: constants of AVFAudio.
    unsafe {
        Ok(objc::dictionary(&[
            (
                constant(AVFormatIDKey)?,
                &*objc::number(kAudioFormatMPEG4AAC.into()),
            ),
            (
                constant(AVSampleRateKey)?,
                &*objc::number(SAMPLE_RATE.into()),
            ),
            (
                constant(AVNumberOfChannelsKey)?,
                &*objc::number(CHANNELS as i64),
            ),
            (constant(AVEncoderBitRateKey)?, &*objc::number(AAC_BIT_RATE)),
        ]))
    }
}
