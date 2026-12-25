//! State that the recording handle and the recording threads share.

use super::clock::RecordingClock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

pub(super) struct Shared {
    clock: Mutex<RecordingClock>,
    stop: AtomicBool,
    keys_visible: AtomicBool,
}

impl Shared {
    pub(super) fn new() -> Self {
        Self {
            clock: Mutex::new(RecordingClock::idle()),
            stop: AtomicBool::new(false),
            keys_visible: AtomicBool::new(true),
        }
    }

    pub(super) fn clock(&self) -> MutexGuard<'_, RecordingClock> {
        self.clock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    pub(super) fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    pub(super) fn set_keys_visible(&self, visible: bool) {
        self.keys_visible.store(visible, Ordering::Release);
    }

    pub(super) fn keys_visible(&self) -> bool {
        self.keys_visible.load(Ordering::Acquire)
    }
}
