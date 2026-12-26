//! The Linux recorder: GStreamer encodes, the screen comes from XShm (X11) or the ScreenCast portal
//! (Wayland). Without the `gstreamer` feature every call reports [`RecordError::Unsupported`].

#[cfg(feature = "gstreamer")]
mod engine;

use crate::{
    AudioDevice, Capabilities, ExportRequest, RecorderBackend, RecorderEvent, Recording,
    RecordingRequest, Result,
};
use std::sync::mpsc::Sender;

/// The Linux recorder.
#[derive(Clone, Copy, Debug, Default)]
pub struct Platform;

#[cfg(feature = "gstreamer")]
impl RecorderBackend for Platform {
    fn capabilities(&self) -> Capabilities {
        engine::capabilities()
    }

    fn audio_devices(&self) -> Result<Vec<AudioDevice>> {
        engine::audio_devices()
    }

    fn start(
        &self,
        request: RecordingRequest,
        events: Sender<RecorderEvent>,
    ) -> Result<Box<dyn Recording>> {
        engine::start(request, events)
    }

    fn export(&self, request: ExportRequest, events: Sender<RecorderEvent>) -> Result<()> {
        engine::export(&request, &events)
    }
}

#[cfg(not(feature = "gstreamer"))]
impl RecorderBackend for Platform {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }

    fn audio_devices(&self) -> Result<Vec<AudioDevice>> {
        Err(without_gstreamer())
    }

    fn start(
        &self,
        _request: RecordingRequest,
        _events: Sender<RecorderEvent>,
    ) -> Result<Box<dyn Recording>> {
        Err(without_gstreamer())
    }

    fn export(&self, _request: ExportRequest, _events: Sender<RecorderEvent>) -> Result<()> {
        Err(without_gstreamer())
    }
}

#[cfg(not(feature = "gstreamer"))]
fn without_gstreamer() -> crate::RecordError {
    crate::RecordError::Unsupported("this build has no GStreamer support for recording".into())
}
