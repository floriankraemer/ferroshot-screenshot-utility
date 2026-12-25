//! macOS recorder: ScreenCaptureKit frames into AVAssetWriter, effects blended with CoreImage.

mod audio_out;
mod clock;
mod compositor;
mod devices;
mod export;
mod hardware;
mod inputs;
mod keys;
mod mic;
mod objc;
mod overlay;
mod pacer;
mod pcm;
mod permissions;
mod pointer;
mod presses;
mod reader;
mod screen;
mod session;
mod shared;
mod tap;
mod target;
mod writer;

use crate::{
    AudioDevice, Capabilities, ExportRequest, InputAccess, RecordError, RecorderBackend,
    RecorderEvent, Recording, RecordingRequest, Result,
};
use std::sync::mpsc::Sender;

/// The macOS recorder.
#[derive(Clone, Copy, Debug, Default)]
pub struct Platform;

impl RecorderBackend for Platform {
    fn capabilities(&self) -> Capabilities {
        if !permissions::os_supported() {
            return Capabilities::default();
        }
        let input_events = if permissions::input_monitoring_granted() {
            InputAccess::Available
        } else {
            InputAccess::NeedsPermission
        };
        Capabilities {
            hardware_encoder: hardware::available(1920, 1080),
            window_target: true,
            input_events,
        }
    }

    fn audio_devices(&self) -> Result<Vec<AudioDevice>> {
        require_supported_os()?;
        Ok(devices::list())
    }

    fn start(
        &self,
        request: RecordingRequest,
        events: Sender<RecorderEvent>,
    ) -> Result<Box<dyn Recording>> {
        require_supported_os()?;
        objc::autoreleased(|| session::start(request, events))
    }

    fn export(&self, request: ExportRequest, events: Sender<RecorderEvent>) -> Result<()> {
        require_supported_os()?;
        objc::autoreleased(|| export::run(&request, &events))
    }
}

fn require_supported_os() -> Result<()> {
    if permissions::os_supported() {
        return Ok(());
    }
    Err(RecordError::Unsupported(
        "recording needs macOS 13 or newer".into(),
    ))
}
