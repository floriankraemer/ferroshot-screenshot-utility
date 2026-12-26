//! GStreamer initialisation, required elements and trial runs.

use crate::{RecordError, Result};
use gstreamer as gst;
use gstreamer::prelude::*;

pub const TRIAL_TIMEOUT: gst::ClockTime = gst::ClockTime::from_seconds(5);

pub fn init() -> Result<()> {
    gst::init().map_err(backend)
}

pub fn backend(cause: impl std::fmt::Display) -> RecordError {
    RecordError::Backend(cause.to_string())
}

pub fn exists(element: &str) -> bool {
    gst::ElementFactory::find(element).is_some()
}

/// The distribution package that ships `element`.
fn package(element: &str) -> &'static str {
    match element {
        "videoconvert" | "videorate" | "audioconvert" | "audioresample" => {
            "gstreamer1.0-plugins-base"
        }
        "mp4mux" | "qtdemux" | "aacparse" | "videocrop" => "gstreamer1.0-plugins-good",
        "pipewiresrc" => "gstreamer1.0-pipewire",
        "avenc_aac" => "gstreamer1.0-libav",
        "x264enc" => "gstreamer1.0-plugins-ugly",
        _ => "gstreamer1.0-plugins-bad",
    }
}

pub fn require(elements: &[&str]) -> Result<()> {
    let Some(missing) = elements.iter().find(|name| !exists(name)) else {
        return Ok(());
    };
    Err(RecordError::MissingPlugin(package(missing).into()))
}

pub fn parse(description: &str) -> Result<gst::Pipeline> {
    let element = gst::parse::launch(description).map_err(backend)?;
    element
        .downcast::<gst::Pipeline>()
        .map_err(|_| backend("not a pipeline"))
}

pub fn element(pipeline: &gst::Pipeline, name: &str) -> Result<gst::Element> {
    pipeline
        .by_name(name)
        .ok_or_else(|| backend(format!("the pipeline has no element {name}")))
}

/// Sets a property only where this version of the element has it.
pub fn set_if_present(element: &gst::Element, name: &str, value: &str) {
    if element.find_property(name).is_some() {
        element.set_property_from_str(name, value);
    }
}

/// Sets an enum property only to a value it has. Hardware encoders build theirs from what the
/// driver can do.
pub fn set_choice(element: &gst::Element, name: &str, nick: &str) {
    let class = element
        .find_property(name)
        .and_then(|property| gst::glib::EnumClass::with_type(property.value_type()));
    if class.is_some_and(|class| class.value_by_nick(nick).is_some()) {
        element.set_property_from_str(name, nick);
    }
}

/// Whether a finite pipeline really runs to its end. Hybrid-GPU machines advertise encoders that
/// only fail once data flows, so the registry alone is not enough.
pub fn runs(description: &str) -> bool {
    let Ok(pipeline) = parse(description) else {
        return false;
    };
    let ok = pipeline.set_state(gst::State::Playing).is_ok() && finished(&pipeline, TRIAL_TIMEOUT);
    let _ = pipeline.set_state(gst::State::Null);
    ok
}

/// Waits for the end of the stream; `false` on an error or a timeout.
pub fn finished(pipeline: &gst::Pipeline, timeout: gst::ClockTime) -> bool {
    let wanted = [gst::MessageType::Eos, gst::MessageType::Error];
    pipeline
        .bus()
        .and_then(|bus| bus.timed_pop_filtered(Some(timeout), &wanted))
        .is_some_and(|message| message.type_() == gst::MessageType::Eos)
}
