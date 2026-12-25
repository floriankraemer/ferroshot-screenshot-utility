use crate::{
    AudioDevice, Capabilities, ExportRequest, RecordError, RecorderBackend, RecorderEvent,
    Recording, RecordingRequest, Result,
};
use std::sync::mpsc::Sender;

/// The Windows recorder.
#[derive(Clone, Copy, Debug, Default)]
pub struct Platform;

impl RecorderBackend for Platform {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }

    fn audio_devices(&self) -> Result<Vec<AudioDevice>> {
        Err(unsupported())
    }

    fn start(
        &self,
        _request: RecordingRequest,
        _events: Sender<RecorderEvent>,
    ) -> Result<Box<dyn Recording>> {
        Err(unsupported())
    }

    fn export(&self, _request: ExportRequest, _events: Sender<RecorderEvent>) -> Result<()> {
        Err(unsupported())
    }
}

fn unsupported() -> RecordError {
    RecordError::Unsupported("recording on Windows".into())
}
