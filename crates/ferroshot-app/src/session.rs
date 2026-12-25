//! The capture state machine: Idle, CountingDown, Capturing, Captured.
//!
//! A capture runs on a worker thread. Every request bumps a generation counter and results carry the
//! generation they were started with, so the result of a cancelled or superseded request is dropped.

use crate::clock::{Clock, SystemClock};
use ferroshot_core::capture::{Capture, CaptureBackend, CaptureError, CaptureMode, CaptureOptions};
use ferroshot_core::geometry::{Monitor, Point, Rect};
use ferroshot_core::settings::{MAX_DELAY_MS, Settings};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Captures kept for the "new capture" flow.
pub const HISTORY_LIMIT: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    CountingDown,
    Capturing,
    Captured,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptureRequest {
    pub mode: CaptureMode,
    /// Overrides the settings for this one capture, including its delay.
    pub options: Option<CaptureOptions>,
}

impl CaptureRequest {
    pub fn new(mode: CaptureMode) -> Self {
        Self {
            mode,
            options: None,
        }
    }

    pub fn with_options(mut self, options: CaptureOptions) -> Self {
        self.options = Some(options);
        self
    }
}

#[derive(Debug)]
pub enum SessionEvent {
    Captured { width: u32, height: u32 },
    Failed(CaptureError),
}

struct Countdown {
    request: CaptureRequest,
    options: CaptureOptions,
    remaining_ms: u64,
    last_tick: Duration,
}

struct Finished {
    generation: u64,
    mode: CaptureMode,
    result: Result<Capture, CaptureError>,
}

pub struct Session {
    backend: Arc<dyn CaptureBackend>,
    clock: Arc<dyn Clock>,
    settings: Settings,
    state: State,
    capture: Option<Arc<Capture>>,
    history: VecDeque<Arc<Capture>>,
    last_region: Option<Rect>,
    generation: u64,
    countdown: Option<Countdown>,
    results: Sender<Finished>,
    inbox: Receiver<Finished>,
}

impl Session {
    pub fn new(backend: Box<dyn CaptureBackend>, settings: Settings) -> Self {
        Self::with_clock(backend, settings, Arc::new(SystemClock::default()))
    }

    pub fn with_clock(
        backend: Box<dyn CaptureBackend>,
        settings: Settings,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let (results, inbox) = channel();
        Self {
            backend: Arc::from(backend),
            clock,
            settings,
            state: State::Idle,
            capture: None,
            history: VecDeque::new(),
            last_region: None,
            generation: 0,
            countdown: None,
            results,
            inbox,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Applies new settings. A countdown or capture already running keeps the options it started with.
    pub fn update_settings(&mut self, mut settings: Settings) {
        settings.validate();
        self.settings = settings;
    }

    /// Empty when the backend cannot list them.
    pub fn monitors(&self) -> Vec<Monitor> {
        self.backend.monitors().unwrap_or_default()
    }

    pub fn pointer(&self) -> Option<Point> {
        self.backend.pointer()
    }

    pub fn capture(&self) -> Option<&Capture> {
        self.capture.as_deref()
    }

    pub fn last_region(&self) -> Option<Rect> {
        self.last_region
    }

    pub fn remaining_ms(&self) -> Option<u64> {
        self.countdown.as_ref().map(|c| c.remaining_ms)
    }

    /// Oldest first, at most [`HISTORY_LIMIT`].
    pub fn history(&self) -> impl ExactSizeIterator<Item = &Capture> {
        self.history.iter().map(Arc::as_ref)
    }

    /// Makes the history entry `index` (0 is the oldest) the current capture.
    pub fn restore(&mut self, index: usize) -> bool {
        let Some(capture) = self.history.get(index).cloned() else {
            return false;
        };
        self.cancel();
        self.capture = Some(capture);
        self.state = State::Captured;
        true
    }

    /// Starts a capture, after the countdown when the effective delay is not zero. A running request is replaced.
    pub fn request_capture(&mut self, request: CaptureRequest) {
        self.generation += 1;
        let options = request
            .options
            .unwrap_or_else(|| self.settings.capture_options());
        let delay_ms = u64::from(options.delay_ms.min(MAX_DELAY_MS));
        let countdown = Countdown {
            request,
            options,
            remaining_ms: delay_ms,
            last_tick: self.clock.now(),
        };
        if delay_ms == 0 {
            return self.spawn(countdown.request.mode, countdown.options);
        }
        self.state = State::CountingDown;
        self.countdown = Some(countdown);
    }

    /// Repeats the last region capture. `false` when no region was captured yet.
    pub fn request_last_region(&mut self) -> bool {
        let Some(region) = self.last_region else {
            return false;
        };
        self.request_capture(CaptureRequest::new(CaptureMode::Region(region)));
        true
    }

    /// Stops a countdown or a running capture; its result will be dropped. Returns whether anything was stopped.
    pub fn cancel(&mut self) -> bool {
        let active = matches!(self.state, State::CountingDown | State::Capturing);
        self.generation += 1;
        self.countdown = None;
        if active {
            self.state = self.settled_state();
        }
        active
    }

    /// Advances the countdown and collects finished captures. Call it every frame.
    pub fn tick(&mut self) -> Vec<SessionEvent> {
        self.advance_countdown();
        let mut events = Vec::new();
        while let Ok(finished) = self.inbox.try_recv() {
            if finished.generation == self.generation {
                events.push(self.finish(finished.mode, finished.result));
            }
        }
        events
    }

    /// Takes a screenshot now on the calling thread, ignoring the delay.
    pub fn take(&mut self, mode: &CaptureMode) -> Result<&Capture, CaptureError> {
        self.generation += 1;
        self.countdown = None;
        self.state = State::Capturing;
        let result = self.backend.capture(mode, &self.settings.capture_options());
        match self.finish(*mode, result) {
            SessionEvent::Failed(err) => Err(err),
            SessionEvent::Captured { .. } => {
                Ok(self.capture.as_deref().expect("capture was just stored"))
            }
        }
    }

    /// Narrows the current capture, a desktop snapshot, to `region`. The snapshot leaves the history
    /// and the cropped capture takes its place.
    pub fn select_region(&mut self, region: Rect) -> Result<&Capture, CaptureError> {
        let snapshot = self
            .capture
            .clone()
            .ok_or(CaptureError::InvalidRegion(region))?;
        let cropped = ferroshot_core::capture::region::crop(&snapshot, region)?;
        self.forget(&snapshot);
        self.store(CaptureMode::Region(region), cropped);
        Ok(self.capture.as_deref().expect("capture was just stored"))
    }

    /// Like [`Session::discard`], and the capture does not stay in the history either.
    pub fn drop_current(&mut self) {
        if let Some(capture) = self.capture.clone() {
            self.forget(&capture);
        }
        self.discard();
    }

    fn forget(&mut self, capture: &Arc<Capture>) {
        self.history.retain(|kept| !Arc::ptr_eq(kept, capture));
    }

    pub fn discard(&mut self) {
        self.generation += 1;
        self.countdown = None;
        self.capture = None;
        self.state = State::Idle;
    }

    fn settled_state(&self) -> State {
        if self.capture.is_some() {
            State::Captured
        } else {
            State::Idle
        }
    }

    fn advance_countdown(&mut self) {
        let now = self.clock.now();
        let Some(countdown) = self.countdown.as_mut() else {
            return;
        };
        let elapsed = now.saturating_sub(countdown.last_tick).as_millis() as u64;
        countdown.last_tick = now;
        countdown.remaining_ms = countdown.remaining_ms.saturating_sub(elapsed);
        if countdown.remaining_ms > 0 {
            return;
        }
        let (mode, options) = (countdown.request.mode, countdown.options);
        self.countdown = None;
        self.spawn(mode, options);
    }

    fn spawn(&mut self, mode: CaptureMode, options: CaptureOptions) {
        self.state = State::Capturing;
        let (backend, results, generation) =
            (self.backend.clone(), self.results.clone(), self.generation);
        std::thread::spawn(move || {
            let result = backend.capture(&mode, &options);
            let _ = results.send(Finished {
                generation,
                mode,
                result,
            });
        });
    }

    fn finish(&mut self, mode: CaptureMode, result: Result<Capture, CaptureError>) -> SessionEvent {
        match result {
            Ok(capture) => self.store(mode, capture),
            Err(err) => {
                self.state = self.settled_state();
                SessionEvent::Failed(err)
            }
        }
    }

    fn store(&mut self, mode: CaptureMode, capture: Capture) -> SessionEvent {
        let (width, height) = capture.image.dimensions();
        if let CaptureMode::Region(region) = mode {
            self.last_region = Some(region);
        }
        let capture = Arc::new(capture);
        self.history.push_back(capture.clone());
        if self.history.len() > HISTORY_LIMIT {
            self.history.pop_front();
        }
        self.capture = Some(capture);
        self.state = State::Captured;
        SessionEvent::Captured { width, height }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;
    use ferroshot_core::capture::sys::mock::MockBackend;
    use std::sync::Mutex;
    use std::time::Instant;

    fn session() -> Session {
        Session::new(Box::new(MockBackend::single()), Settings::default())
    }

    fn timed_session(delay_ms: u32) -> (Session, ManualClock) {
        let clock = ManualClock::default();
        let settings = Settings {
            delay_ms,
            ..Settings::default()
        };
        let session = Session::with_clock(
            Box::new(MockBackend::single()),
            settings,
            Arc::new(clock.clone()),
        );
        (session, clock)
    }

    fn wait_for_events(session: &mut Session) -> Vec<SessionEvent> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let events = session.tick();
            if !events.is_empty() {
                return events;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("no capture result within 5 s");
    }

    #[test]
    fn select_region_replaces_the_snapshot_with_the_cropped_capture() {
        let mut session = session();
        session.take(&CaptureMode::FullScreen).unwrap();
        let region = Rect::new(10, 20, 30, 40);
        let cropped = session.select_region(region).unwrap();
        assert_eq!(cropped.origin, region);
        assert_eq!(session.history().len(), 1);
        assert_eq!(session.last_region(), Some(region));
        assert_eq!(session.state(), State::Captured);
    }

    #[test]
    fn select_region_without_a_snapshot_or_outside_the_desktop_fails() {
        let mut session = session();
        assert!(session.select_region(Rect::new(0, 0, 5, 5)).is_err());
        session.take(&CaptureMode::FullScreen).unwrap();
        assert!(session.select_region(Rect::new(5000, 0, 5, 5)).is_err());
        assert_eq!(session.history().len(), 1);
    }

    #[test]
    fn drop_current_removes_the_capture_from_the_history() {
        let mut session = session();
        session.take(&CaptureMode::FullScreen).unwrap();
        session.drop_current();
        assert_eq!(session.history().len(), 0);
        assert_eq!(session.state(), State::Idle);
    }

    #[test]
    fn take_moves_from_idle_to_captured_and_discard_resets() {
        let mut session = session();
        assert_eq!(session.state(), State::Idle);
        session.take(&CaptureMode::FullScreen).unwrap();
        assert_eq!(session.state(), State::Captured);
        assert!(session.capture().is_some());
        session.discard();
        assert_eq!(session.state(), State::Idle);
    }

    #[test]
    fn a_failed_capture_leaves_the_session_idle() {
        let mut session = Session::new(
            Box::new(MockBackend::new(Vec::new(), None)),
            Settings::default(),
        );
        assert!(session.take(&CaptureMode::CurrentMonitor).is_err());
        assert_eq!(session.state(), State::Idle);
        assert!(session.capture().is_none());
    }

    #[test]
    fn without_delay_the_request_captures_on_the_worker() {
        let mut session = session();
        session.request_capture(CaptureRequest::new(CaptureMode::FullScreen));
        assert_eq!(session.state(), State::Capturing);
        let events = wait_for_events(&mut session);
        assert!(matches!(events[..], [SessionEvent::Captured { .. }]));
        assert_eq!(session.state(), State::Captured);
        assert!(session.capture().is_some());
    }

    #[test]
    fn the_countdown_follows_the_clock_and_then_captures() {
        let (mut session, clock) = timed_session(3000);
        session.request_capture(CaptureRequest::new(CaptureMode::FullScreen));
        assert_eq!(session.state(), State::CountingDown);
        assert_eq!(session.remaining_ms(), Some(3000));
        clock.advance_ms(1000);
        session.tick();
        assert_eq!(session.remaining_ms(), Some(2000));
        assert_eq!(session.state(), State::CountingDown);
        clock.advance_ms(2500);
        session.tick();
        assert_eq!(session.state(), State::Capturing);
        assert_eq!(session.remaining_ms(), None);
        assert!(matches!(
            wait_for_events(&mut session)[..],
            [SessionEvent::Captured { .. }]
        ));
    }

    #[test]
    fn request_options_override_the_settings_delay() {
        let (mut session, _) = timed_session(3000);
        let instant = CaptureOptions::default();
        session.request_capture(CaptureRequest::new(CaptureMode::FullScreen).with_options(instant));
        assert_eq!(session.state(), State::Capturing);
        wait_for_events(&mut session);
        let delayed = CaptureOptions {
            delay_ms: 500,
            ..instant
        };
        session.request_capture(CaptureRequest::new(CaptureMode::FullScreen).with_options(delayed));
        assert_eq!(session.remaining_ms(), Some(500));
    }

    #[test]
    fn cancelling_a_countdown_returns_to_the_settled_state() {
        let (mut session, clock) = timed_session(1000);
        session.request_capture(CaptureRequest::new(CaptureMode::FullScreen));
        assert!(session.cancel());
        assert_eq!(session.state(), State::Idle);
        clock.advance_ms(5000);
        assert!(session.tick().is_empty());
        assert_eq!(session.state(), State::Idle);
        assert!(!session.cancel());
    }

    #[test]
    fn cancelling_while_captured_keeps_the_previous_capture() {
        let (mut session, _) = timed_session(1000);
        session.take(&CaptureMode::FullScreen).unwrap();
        session.request_capture(CaptureRequest::new(CaptureMode::FullScreen));
        assert_eq!(session.state(), State::CountingDown);
        session.cancel();
        assert_eq!(session.state(), State::Captured);
        assert!(session.capture().is_some());
    }

    struct GatedBackend {
        inner: MockBackend,
        gate: Mutex<Option<Receiver<()>>>,
    }

    impl CaptureBackend for GatedBackend {
        fn monitors(&self) -> Result<Vec<ferroshot_core::geometry::Monitor>, CaptureError> {
            self.inner.monitors()
        }

        fn capture(
            &self,
            mode: &CaptureMode,
            opts: &CaptureOptions,
        ) -> Result<Capture, CaptureError> {
            let gate = self.gate.lock().unwrap().take();
            if let Some(gate) = gate {
                let _ = gate.recv();
            }
            self.inner.capture(mode, opts)
        }

        fn pointer(&self) -> Option<ferroshot_core::geometry::Point> {
            self.inner.pointer()
        }
    }

    #[test]
    fn the_result_of_a_superseded_request_is_dropped() {
        let (release, gate) = channel();
        let backend = GatedBackend {
            inner: MockBackend::single(),
            gate: Mutex::new(Some(gate)),
        };
        let mut session = Session::new(Box::new(backend), Settings::default());
        session.request_capture(CaptureRequest::new(CaptureMode::FullScreen));
        let region = Rect::new(0, 0, 40, 30);
        session.request_capture(CaptureRequest::new(CaptureMode::Region(region)));
        let events = wait_for_events(&mut session);
        assert!(matches!(
            events[..],
            [SessionEvent::Captured {
                width: 40,
                height: 30
            }]
        ));
        release.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_millis(200);
        while Instant::now() < deadline {
            assert!(session.tick().is_empty());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(session.capture().unwrap().image.dimensions(), (40, 30));
        assert_eq!(session.history().len(), 1);
    }

    #[test]
    fn a_cancelled_capture_never_reports() {
        let (release, gate) = channel();
        let backend = GatedBackend {
            inner: MockBackend::single(),
            gate: Mutex::new(Some(gate)),
        };
        let mut session = Session::new(Box::new(backend), Settings::default());
        session.request_capture(CaptureRequest::new(CaptureMode::FullScreen));
        assert!(session.cancel());
        release.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_millis(200);
        while Instant::now() < deadline {
            assert!(session.tick().is_empty());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(session.state(), State::Idle);
        assert!(session.capture().is_none());
    }

    #[test]
    fn a_failed_worker_capture_reports_and_settles() {
        let mut session = Session::new(
            Box::new(MockBackend::new(Vec::new(), None)),
            Settings::default(),
        );
        session.request_capture(CaptureRequest::new(CaptureMode::CurrentMonitor));
        let events = wait_for_events(&mut session);
        assert!(matches!(events[..], [SessionEvent::Failed(_)]));
        assert_eq!(session.state(), State::Idle);
    }

    #[test]
    fn region_captures_are_remembered_and_repeatable() {
        let mut session = session();
        assert!(!session.request_last_region());
        let region = Rect::new(5, 6, 20, 10);
        session.take(&CaptureMode::Region(region)).unwrap();
        session.take(&CaptureMode::FullScreen).unwrap();
        assert_eq!(session.last_region(), Some(region));
        assert!(session.request_last_region());
        wait_for_events(&mut session);
        assert_eq!(session.capture().unwrap().image.dimensions(), (20, 10));
    }

    #[test]
    fn history_is_bounded_and_restorable() {
        let mut session = session();
        for w in 1..=(HISTORY_LIMIT as u32 + 2) {
            session
                .take(&CaptureMode::Region(Rect::new(0, 0, w, 5)))
                .unwrap();
        }
        assert_eq!(session.history().len(), HISTORY_LIMIT);
        assert_eq!(session.history().next().unwrap().image.width(), 3);
        session.discard();
        assert!(session.restore(0));
        assert_eq!(session.state(), State::Captured);
        assert_eq!(session.capture().unwrap().image.width(), 3);
        assert!(!session.restore(HISTORY_LIMIT));
    }

    #[test]
    fn update_settings_validates_and_applies() {
        let mut session = session();
        session.update_settings(Settings {
            delay_ms: u32::MAX,
            ..Settings::default()
        });
        assert_eq!(session.settings().delay_ms, MAX_DELAY_MS);
    }
}
