//! One AVCaptureSession per microphone.

use super::objc::{self, SendRef};
use super::shared::Shared;
use super::{clock, pcm};
use crate::Result;
use crate::audio::{CHANNELS, SAMPLE_RATE};
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVCaptureAudioDataOutput, AVCaptureAudioDataOutputSampleBufferDelegate, AVCaptureConnection,
    AVCaptureDevice, AVCaptureDeviceInput, AVCaptureOutput, AVCaptureSession,
};
use objc2_avf_audio::{
    AVFormatIDKey, AVLinearPCMBitDepthKey, AVLinearPCMIsBigEndianKey, AVLinearPCMIsFloatKey,
    AVLinearPCMIsNonInterleaved, AVNumberOfChannelsKey, AVSampleRateKey,
};
use objc2_core_audio_types::kAudioFormatLinearPCM;
use objc2_core_media::{CMClock, CMSampleBuffer};
use std::sync::{Arc, OnceLock};

struct Ivars {
    shared: Arc<Shared>,
    device: usize,
    /// The clock of the session's time stamps, known once it runs.
    clock: OnceLock<SendRef<Retained<CMClock>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "FerroshotMicOutput"]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl AVCaptureAudioDataOutputSampleBufferDelegate for Delegate {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn output(
            &self,
            _output: &AVCaptureOutput,
            sample: &CMSampleBuffer,
            _connection: &AVCaptureConnection,
        ) {
            objc::autoreleased(|| self.accept(sample));
        }
    }
);

impl Delegate {
    fn new(shared: Arc<Shared>, device: usize) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars {
            shared,
            device,
            clock: OnceLock::new(),
        });
        // SAFETY: the designated initialiser of NSObject.
        unsafe { msg_send![super(this), init] }
    }

    fn accept(&self, sample: &CMSampleBuffer) {
        let ivars = self.ivars();
        let Some(source) = ivars.clock.get() else {
            return;
        };
        // SAFETY: a plain read of a live sample buffer.
        let stamp = clock::to_host(unsafe { sample.presentation_time_stamp() }, &source.0);
        if let Some((format, samples)) = pcm::read(sample) {
            ivars
                .shared
                .push_audio(ivars.device, format, stamp, &samples);
        }
    }
}

pub struct Mic {
    session: SendRef<Retained<AVCaptureSession>>,
    device: SendRef<Retained<AVCaptureDevice>>,
    /// The output does not hold its delegate strongly.
    _delegate: SendRef<Retained<Delegate>>,
    _queue: DispatchRetained<DispatchQueue>,
    /// Index in the audio settings.
    pub index: usize,
}

impl Mic {
    /// Blocks until the device runs.
    pub fn start(
        device: Retained<AVCaptureDevice>,
        index: usize,
        shared: Arc<Shared>,
    ) -> Result<Self> {
        let delegate = Delegate::new(shared, index);
        let queue = DispatchQueue::new("ferroshot.record.mic", DispatchQueueAttr::SERIAL);
        let session = session(&device, &delegate, &queue)?;
        // SAFETY: the session is configured; starting blocks until it runs.
        unsafe {
            session.startRunning();
            if let Some(clock) = session.synchronizationClock() {
                let _ = delegate.ivars().clock.set(SendRef(clock));
            }
        }
        Ok(Self {
            session: SendRef(session),
            device: SendRef(device),
            _delegate: SendRef(delegate),
            _queue: queue,
            index,
        })
    }

    pub fn name(&self) -> String {
        // SAFETY: a plain property read.
        unsafe { self.device.0.localizedName() }.to_string()
    }

    pub fn connected(&self) -> bool {
        // SAFETY: a plain property read.
        unsafe { self.device.0.isConnected() }
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        // SAFETY: stopping a session is allowed in any state.
        unsafe { self.session.0.stopRunning() };
    }
}

fn session(
    device: &AVCaptureDevice,
    delegate: &Delegate,
    queue: &DispatchQueue,
) -> Result<Retained<AVCaptureSession>> {
    let rejected = || objc::backend("cannot use the microphone");
    // SAFETY: standard capture graph set-up; every object is checked before it is added.
    unsafe {
        let session = AVCaptureSession::new();
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(device)
            .map_err(|e| objc::ns_error("cannot open the microphone", &e))?;
        if !session.canAddInput(&input) {
            return Err(rejected());
        }
        session.addInput(&input);
        let output = AVCaptureAudioDataOutput::new();
        let settings = pcm_settings()?;
        output.setAudioSettings(Some(&settings));
        output.setSampleBufferDelegate_queue(Some(ProtocolObject::from_ref(delegate)), Some(queue));
        if !session.canAddOutput(&output) {
            return Err(rejected());
        }
        session.addOutput(&output);
        Ok(session)
    }
}

/// 48 kHz stereo interleaved float, whatever the device delivers natively.
fn pcm_settings() -> Result<objc::Settings> {
    let missing = || objc::backend("AVFAudio is missing a constant");
    // SAFETY: constants of AVFAudio.
    unsafe {
        Ok(objc::dictionary(&[
            (
                AVFormatIDKey.ok_or_else(missing)?,
                &*objc::number(kAudioFormatLinearPCM.into()),
            ),
            (
                AVSampleRateKey.ok_or_else(missing)?,
                &*objc::number(SAMPLE_RATE.into()),
            ),
            (
                AVNumberOfChannelsKey.ok_or_else(missing)?,
                &*objc::number(CHANNELS as i64),
            ),
            (
                AVLinearPCMBitDepthKey.ok_or_else(missing)?,
                &*objc::number(32),
            ),
            (
                AVLinearPCMIsFloatKey.ok_or_else(missing)?,
                &*objc::flag(true),
            ),
            (
                AVLinearPCMIsNonInterleaved.ok_or_else(missing)?,
                &*objc::flag(false),
            ),
            (
                AVLinearPCMIsBigEndianKey.ok_or_else(missing)?,
                &*objc::flag(false),
            ),
        ]))
    }
}
