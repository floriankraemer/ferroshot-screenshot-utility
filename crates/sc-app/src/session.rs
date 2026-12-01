use sc_core::capture::{Capture, CaptureBackend, CaptureError, CaptureMode};
use sc_core::settings::Settings;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    CountingDown,
    Capturing,
    Captured,
}

/// One capture at a time: the backend, the settings it runs with and the last result.
pub struct Session {
    backend: Box<dyn CaptureBackend>,
    settings: Settings,
    state: State,
    capture: Option<Capture>,
}

impl Session {
    pub fn new(backend: Box<dyn CaptureBackend>, settings: Settings) -> Self {
        Self {
            backend,
            settings,
            state: State::Idle,
            capture: None,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn capture(&self) -> Option<&Capture> {
        self.capture.as_ref()
    }

    /// Takes a screenshot now. A failure leaves the session idle and keeps no previous result.
    pub fn take(&mut self, mode: &CaptureMode) -> Result<&Capture, CaptureError> {
        self.state = State::Capturing;
        self.capture = None;
        let result = self.backend.capture(mode, &self.settings.capture_options());
        self.state = if result.is_ok() {
            State::Captured
        } else {
            State::Idle
        };
        self.capture = Some(result?);
        Ok(self.capture.as_ref().expect("capture was just stored"))
    }

    pub fn discard(&mut self) {
        self.capture = None;
        self.state = State::Idle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_core::capture::sys::mock::MockBackend;

    #[test]
    fn take_moves_from_idle_to_captured_and_discard_resets() {
        let mut session = Session::new(Box::new(MockBackend::single()), Settings::default());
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
}
