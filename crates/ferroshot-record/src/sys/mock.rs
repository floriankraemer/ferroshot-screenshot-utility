//! Deterministic recorder for tests: nothing is captured, every call is logged, and `stop` writes
//! placeholder files and returns a fixed summary.

use crate::{
    AudioDevice, AudioKind, Capabilities, ExportRequest, InputAccess, RecordError, RecorderBackend,
    RecorderEvent, Recording, RecordingRequest, Result, Summary, project,
};
use ferroshot_core::settings::recording::EffectsMode;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Duration reported by every mock recording.
pub const MOCK_DURATION: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq)]
pub enum MockCall {
    Start(RecordingRequest),
    Pause,
    Resume,
    SetKeysVisible(bool),
    Stop,
    Export(ExportRequest),
}

type Log = Arc<Mutex<Vec<MockCall>>>;

fn record(log: &Log, call: MockCall) {
    log.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(call);
}

/// Clones share the call log.
#[derive(Clone)]
pub struct MockRecorder {
    capabilities: Capabilities,
    events: Vec<RecorderEvent>,
    error: Option<RecordError>,
    log: Log,
}

impl Default for MockRecorder {
    fn default() -> Self {
        Self {
            capabilities: Capabilities {
                hardware_encoder: true,
                window_target: true,
                input_events: InputAccess::Available,
            },
            events: Vec::new(),
            error: None,
            log: Log::default(),
        }
    }
}

impl MockRecorder {
    pub fn with_capabilities(mut self, capabilities: Capabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// Sent right after [`RecorderEvent::Started`].
    pub fn with_events(mut self, events: Vec<RecorderEvent>) -> Self {
        self.events = events;
        self
    }

    /// Makes `start` and `export` fail.
    pub fn with_error(mut self, error: RecordError) -> Self {
        self.error = Some(error);
        self
    }

    pub fn calls(&self) -> Vec<MockCall> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn check(&self) -> Result<()> {
        self.error.clone().map_or(Ok(()), Err)
    }
}

impl RecorderBackend for MockRecorder {
    fn capabilities(&self) -> Capabilities {
        self.capabilities
    }

    /// One microphone `mock-mic` and one system source `mock-system`.
    fn audio_devices(&self) -> Result<Vec<AudioDevice>> {
        let device = |id: &str, name: &str, kind| AudioDevice {
            id: id.into(),
            name: name.into(),
            kind,
        };
        Ok(vec![
            device("mock-mic", "Mock Microphone", AudioKind::Microphone),
            device("mock-system", "Mock System Audio", AudioKind::System),
        ])
    }

    fn start(
        &self,
        request: RecordingRequest,
        events: Sender<RecorderEvent>,
    ) -> Result<Box<dyn Recording>> {
        record(&self.log, MockCall::Start(request.clone()));
        self.check()?;
        for event in std::iter::once(RecorderEvent::Started).chain(self.events.clone()) {
            // A closed receiver is allowed by the contract.
            let _ = events.send(event);
        }
        Ok(Box::new(MockRecording {
            request,
            log: self.log.clone(),
        }))
    }

    fn export(&self, request: ExportRequest, events: Sender<RecorderEvent>) -> Result<()> {
        record(&self.log, MockCall::Export(request.clone()));
        self.check()?;
        std::fs::write(&request.output, b"mock export")?;
        let _ = events.send(RecorderEvent::ExportProgress(1.0));
        Ok(())
    }
}

struct MockRecording {
    request: RecordingRequest,
    log: Log,
}

impl Recording for MockRecording {
    fn pause(&mut self) {
        record(&self.log, MockCall::Pause);
    }

    fn resume(&mut self) {
        record(&self.log, MockCall::Resume);
    }

    fn set_keys_visible(&mut self, visible: bool) {
        record(&self.log, MockCall::SetKeysVisible(visible));
    }

    fn stop(self: Box<Self>) -> Result<Summary> {
        record(&self.log, MockCall::Stop);
        let path = self.request.output;
        std::fs::write(&path, b"mock recording")?;
        let layered = self.request.settings.effects_mode == EffectsMode::SeparateLayer;
        let project = layered.then(|| project::path_for(&path));
        if let Some(file) = &project {
            std::fs::write(file, b"mock project")?;
        }
        Ok(Summary {
            path,
            project,
            duration: MOCK_DURATION,
            frames: u64::from(self.request.settings.fps),
            dropped: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RecordingSettings, Target};
    use std::sync::mpsc;

    #[test]
    fn a_layered_recording_logs_the_calls_and_writes_both_files() {
        let dir = tempfile::tempdir().unwrap();
        let recorder = MockRecorder::default();
        let (events, received) = mpsc::channel();
        let request = RecordingRequest {
            target: Target::Monitor(0),
            output: dir.path().join("clip.mp4"),
            settings: RecordingSettings {
                effects_mode: EffectsMode::SeparateLayer,
                ..RecordingSettings::default()
            },
            include_pointer: true,
        };
        let mut recording = recorder.start(request.clone(), events).unwrap();
        recording.pause();
        let summary = recording.stop().unwrap();
        assert_eq!(received.recv().unwrap(), RecorderEvent::Started);
        assert!(summary.path.exists());
        assert!(summary.project.unwrap().exists());
        assert_eq!(
            recorder.calls(),
            [MockCall::Start(request), MockCall::Pause, MockCall::Stop]
        );
    }
}
