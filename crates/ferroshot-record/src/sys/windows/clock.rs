//! The one clock of a recording: the performance counter, which WASAPI also stamps audio with.

use crate::Timeline;
use std::time::Duration;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

pub(super) fn now() -> Duration {
    let (mut counter, mut frequency) = (0, 0);
    // SAFETY: both calls write one integer and cannot fail on supported Windows versions.
    unsafe {
        let _ = QueryPerformanceCounter(&mut counter);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    let nanos = i128::from(counter) * 1_000_000_000 / i128::from(frequency.max(1));
    Duration::from_nanos(nanos as u64)
}

/// A [`Timeline`] that also knows the length of the recording while it is paused.
pub(super) struct RecordingClock {
    timeline: Timeline,
    paused_length: Option<Duration>,
}

impl RecordingClock {
    /// Before the start: nothing has a place in the recording and it is empty.
    pub(super) fn idle() -> Self {
        Self::at(Duration::MAX)
    }

    pub(super) fn start() -> Self {
        Self::at(now())
    }

    fn at(zero: Duration) -> Self {
        Self {
            timeline: Timeline::new(zero),
            paused_length: None,
        }
    }

    pub(super) fn pause(&mut self) {
        let now = now();
        if self.paused_length.is_none() {
            self.paused_length = self.timeline.position(now);
        }
        self.timeline.pause(now);
    }

    pub(super) fn resume(&mut self) {
        self.paused_length = None;
        self.timeline.resume(now());
    }

    pub(super) fn is_paused(&self) -> bool {
        self.paused_length.is_some()
    }

    pub(super) fn position(&self, stamp: Duration) -> Option<Duration> {
        self.timeline.position(stamp)
    }

    pub(super) fn length(&self) -> Duration {
        self.paused_length
            .or_else(|| self.timeline.position(now()))
            .unwrap_or_default()
    }
}
