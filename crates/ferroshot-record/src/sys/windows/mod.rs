//! The Windows recorder: Windows Graphics Capture, Direct3D 11, Media Foundation and WASAPI.

mod audio;
mod capture;
mod clock;
mod com;
mod compose;
mod convert;
mod d3d;
mod decoder;
mod encoder;
mod export;
#[cfg(test)]
mod export_tests;
mod fail;
mod hooks;
mod inputs;
mod keygate;
mod keys;
mod mft;
mod pipeline;
mod pointer;
mod session;
mod shared;
mod stats;
mod target;
mod video;

use crate::{
    AudioDevice, Capabilities, ExportRequest, InputAccess, RecorderBackend, RecorderEvent,
    Recording, RecordingRequest, Result,
};
use std::sync::mpsc::Sender;

/// The Windows recorder.
#[derive(Clone, Copy, Debug, Default)]
pub struct Platform;

impl RecorderBackend for Platform {
    fn capabilities(&self) -> Capabilities {
        let hardware = com::on_com_thread(|| Ok(encoder::hardware_available()));
        Capabilities {
            hardware_encoder: hardware.unwrap_or(false),
            window_target: true,
            input_events: InputAccess::Available,
        }
    }

    fn audio_devices(&self) -> Result<Vec<AudioDevice>> {
        com::on_com_thread(audio::list)
    }

    fn start(
        &self,
        request: RecordingRequest,
        events: Sender<RecorderEvent>,
    ) -> Result<Box<dyn Recording>> {
        Ok(Box::new(session::start(request, events)?))
    }

    fn export(&self, request: ExportRequest, events: Sender<RecorderEvent>) -> Result<()> {
        com::on_com_thread(|| export::run(&request, &events))
    }
}
