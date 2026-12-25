//! What the capture callbacks and the writing thread share.

use super::clock;
use super::objc::SendRef;
use crate::audio::{InputFormat, Mixer};
use crate::{RecordError, RecorderEvent, Timeline};
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVPixelBuffer;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// The latest screen content. Only one is kept, so nothing ever queues up.
pub struct Frame {
    pub buffer: SendRef<CFRetained<CVPixelBuffer>>,
    /// Host clock.
    pub stamp: Duration,
    pub serial: u64,
}

pub struct Shared {
    timeline: Mutex<Timeline>,
    mixer: Mutex<Mixer>,
    frame: Mutex<Option<Frame>>,
    events: Sender<RecorderEvent>,
    failed: AtomicBool,
    pub stopping: AtomicBool,
    pub keys_visible: AtomicBool,
    /// Set when key releases may go unseen, so the writing thread ends the presses itself.
    pub release_due: AtomicBool,
}

impl Shared {
    pub fn new(mixer: Mixer, events: Sender<RecorderEvent>) -> Self {
        Self {
            // Nothing is on the timeline until `start_clock`.
            timeline: Mutex::new(Timeline::new(Duration::MAX)),
            mixer: Mutex::new(mixer),
            frame: Mutex::new(None),
            events,
            failed: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
            keys_visible: AtomicBool::new(true),
            release_due: AtomicBool::new(false),
        }
    }

    /// Makes now the recording time zero.
    pub fn start_clock(&self) {
        *self.timeline() = Timeline::new(clock::now());
    }

    pub fn timeline(&self) -> MutexGuard<'_, Timeline> {
        lock(&self.timeline)
    }

    pub fn mixer(&self) -> MutexGuard<'_, Mixer> {
        lock(&self.mixer)
    }

    pub fn frame(&self) -> MutexGuard<'_, Option<Frame>> {
        lock(&self.frame)
    }

    pub fn store_frame(&self, buffer: CFRetained<CVPixelBuffer>, stamp: Duration) {
        let mut frame = self.frame();
        let serial = frame.as_ref().map_or(0, |old| old.serial + 1);
        *frame = Some(Frame {
            buffer: SendRef(buffer),
            stamp,
            serial,
        });
    }

    /// `stamp` is the host clock of the first sample. Audio from before the start or from a pause
    /// is discarded.
    pub fn push_audio(&self, device: usize, format: InputFormat, stamp: Duration, samples: &[f32]) {
        let Some(at) = self.timeline().position(stamp) else {
            return;
        };
        self.mixer().push(device, format, at, samples);
    }

    pub fn send(&self, event: RecorderEvent) {
        let _ = self.events.send(event);
    }

    /// Reports the first failure only.
    pub fn fail(&self, error: RecordError) {
        if !self.failed.swap(true, Ordering::Relaxed) {
            self.send(RecorderEvent::Failed(error));
        }
    }
}

/// A panic aborts the release build, so a poisoned lock only occurs in tests.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
