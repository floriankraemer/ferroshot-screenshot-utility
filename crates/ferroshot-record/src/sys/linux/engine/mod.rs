mod area;
mod audio;
mod codecs;
mod devices;
#[cfg(test)]
mod e2e_tests;
mod evdev_input;
mod export;
mod keys;
mod plugins;
mod pointer;
mod portal;
mod pw_cursor;
mod recording;
mod remux;
mod shared;
mod sink;
mod source;
mod sprites;
mod video;
mod x11_capture;
mod x11_input;

use crate::{
    AudioDevice, Capabilities, ExportRequest, InputAccess, RecorderEvent, Recording,
    RecordingRequest, Result,
};
use source::Session;
use std::sync::mpsc::Sender;

pub fn capabilities() -> Capabilities {
    let session = Session::current();
    Capabilities {
        hardware_encoder: codecs::video().is_ok_and(|choice| choice.encoder.is_hardware()),
        window_target: session == Some(Session::Wayland),
        input_events: input_access(session),
    }
}

fn input_access(session: Option<Session>) -> InputAccess {
    match session {
        Some(Session::X11) if x11_input::available() => InputAccess::Available,
        // Whether the user opted in is a setting, which this call does not see.
        Some(Session::Wayland) if evdev_input::readable() => InputAccess::NeedsOptIn,
        Some(Session::Wayland) => InputAccess::NeedsPermission,
        _ => InputAccess::Unavailable,
    }
}

pub fn audio_devices() -> Result<Vec<AudioDevice>> {
    let found = devices::list()?;
    Ok(found.into_iter().map(|device| device.info).collect())
}

pub fn start(
    request: RecordingRequest,
    events: Sender<RecorderEvent>,
) -> Result<Box<dyn Recording>> {
    Ok(Box::new(recording::start(request, events)?))
}

pub fn export(request: &ExportRequest, events: &Sender<RecorderEvent>) -> Result<()> {
    export::run(request, events)
}
