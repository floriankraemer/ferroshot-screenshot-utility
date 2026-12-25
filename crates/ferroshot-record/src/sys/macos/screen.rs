//! The ScreenCaptureKit stream: frames, and the system audio.

use super::objc::{self, SendRef};
use super::shared::Shared;
use super::target::Source;
use super::{clock, pcm};
use crate::{RecordError, Result};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_core_graphics::kCGColorSpaceSRGB;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::kCVPixelFormatType_32BGRA;
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{
    SCStream, SCStreamConfiguration, SCStreamDelegate, SCStreamOutput, SCStreamOutputType,
};
use std::sync::Arc;
use std::sync::mpsc;

pub struct Options {
    pub fps: u32,
    pub show_cursor: bool,
    /// Index of the system audio in the audio settings, if it is recorded.
    pub system_audio: Option<usize>,
}

struct Ivars {
    shared: Arc<Shared>,
    audio_device: Option<usize>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "FerroshotStreamOutput"]
    #[ivars = Ivars]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn output(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            objc::autoreleased(|| self.accept(sample, kind));
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _stream: &SCStream, error: &NSError) {
            let error = objc::ns_error("the screen capture stopped", error);
            self.ivars().shared.fail(error);
        }
    }
);

impl Output {
    fn new(shared: Arc<Shared>, audio_device: Option<usize>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars {
            shared,
            audio_device,
        });
        // SAFETY: the designated initialiser of NSObject.
        unsafe { msg_send![super(this), init] }
    }

    fn accept(&self, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
        // SAFETY: plain reads of a live sample buffer.
        let stamp = clock::duration(unsafe { sample.presentation_time_stamp() });
        let shared = &self.ivars().shared;
        if kind == SCStreamOutputType::Screen {
            // Idle and blank samples carry no image.
            // SAFETY: as above.
            if let Some(buffer) = unsafe { sample.image_buffer() } {
                shared.store_frame(buffer, stamp);
            }
            return;
        }
        let Some(device) = self.ivars().audio_device else {
            return;
        };
        if let Some((format, samples)) = pcm::read(sample) {
            shared.push_audio(device, format, stamp, &samples);
        }
    }
}

pub struct Screen {
    stream: SendRef<Retained<SCStream>>,
    /// The stream holds neither its output nor its delegate strongly.
    _output: SendRef<Retained<Output>>,
    _queues: Vec<DispatchRetained<DispatchQueue>>,
}

impl Screen {
    pub fn start(source: &Source, options: &Options, shared: Arc<Shared>) -> Result<Self> {
        let output = Output::new(shared, options.system_audio);
        let config = configuration(source, options);
        // SAFETY: filter, configuration and delegate are valid; the delegate is kept alive.
        let stream = unsafe {
            SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &source.filter,
                &config,
                Some(ProtocolObject::from_ref(&*output)),
            )
        };
        let mut kinds = vec![SCStreamOutputType::Screen];
        kinds.extend(options.system_audio.map(|_| SCStreamOutputType::Audio));
        let queues = kinds
            .into_iter()
            .map(|kind| add_output(&stream, &output, kind))
            .collect::<Result<Vec<_>>>()?;
        let (sender, receiver) = mpsc::channel();
        let handler = completion(sender);
        // SAFETY: the handler is copied by the framework.
        unsafe { stream.startCaptureWithCompletionHandler(Some(&handler)) };
        if let Some(why) = objc::wait(&receiver, "starting the screen capture")? {
            return Err(RecordError::Backend(why));
        }
        Ok(Self {
            stream: SendRef(stream),
            _output: SendRef(output),
            _queues: queues,
        })
    }

    pub fn stop(&self) {
        let (sender, receiver) = mpsc::channel();
        let handler = completion(sender);
        // SAFETY: the handler is copied by the framework.
        unsafe {
            self.stream
                .0
                .stopCaptureWithCompletionHandler(Some(&handler))
        };
        // A stream that the system already stopped answers with an error, which is no news.
        let _ = objc::wait(&receiver, "stopping the screen capture");
    }
}

fn completion(sender: mpsc::Sender<Option<String>>) -> RcBlock<dyn Fn(*mut NSError)> {
    RcBlock::new(move |error: *mut NSError| {
        // SAFETY: the framework passes a valid error or nil.
        let why = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
        let _ = sender.send(why);
    })
}

fn add_output(
    stream: &SCStream,
    output: &Output,
    kind: SCStreamOutputType,
) -> Result<DispatchRetained<DispatchQueue>> {
    let queue = DispatchQueue::new("ferroshot.record.stream", DispatchQueueAttr::SERIAL);
    // SAFETY: the output implements the protocol and the queue is serial.
    unsafe {
        stream.addStreamOutput_type_sampleHandlerQueue_error(
            ProtocolObject::from_ref(output),
            kind,
            Some(&queue),
        )
    }
    .map_err(|e| objc::ns_error("cannot read the screen capture", &e))?;
    Ok(queue)
}

fn configuration(source: &Source, options: &Options) -> Retained<SCStreamConfiguration> {
    // SAFETY: a new configuration object and plain property writes with values in range.
    unsafe {
        let config = SCStreamConfiguration::new();
        config.setWidth(source.width as usize);
        config.setHeight(source.height as usize);
        if let Some(crop) = source.crop {
            config.setSourceRect(crop);
        }
        config.setShowsCursor(options.show_cursor);
        config.setPixelFormat(kCVPixelFormatType_32BGRA);
        config.setColorSpaceName(kCGColorSpaceSRGB);
        config.setMinimumFrameInterval(CMTime::new(1, options.fps as i32));
        // One surface is held as the latest frame, and the encoder keeps a few more.
        config.setQueueDepth(8);
        if options.system_audio.is_some() {
            config.setCapturesAudio(true);
            config.setExcludesCurrentProcessAudio(true);
            config.setSampleRate(crate::audio::SAMPLE_RATE as isize);
            config.setChannelCount(crate::audio::CHANNELS as isize);
        }
        config
    }
}
