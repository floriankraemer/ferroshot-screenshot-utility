//! Audio devices as GStreamer's device monitor reports them.

use super::plugins;
use crate::{AudioDevice, AudioKind, Result};
use gstreamer as gst;
use gstreamer::prelude::*;

pub struct Found {
    pub info: AudioDevice,
    device: gst::Device,
}

fn property(device: &gst::Device, name: &str) -> Option<String> {
    device.properties()?.get::<String>(name).ok()
}

/// What stays the same across restarts.
fn id(device: &gst::Device) -> String {
    let pulse = || {
        let element = device.create_element(None).ok()?;
        element.find_property("device")?;
        element.property::<Option<String>>("device")
    };
    property(device, "node.name")
        .or_else(pulse)
        .unwrap_or_else(|| device.display_name().into())
}

/// Sinks are only usable where PipeWire can capture them; PulseAudio offers their monitors as
/// sources instead.
fn kind(device: &gst::Device) -> Option<AudioKind> {
    if device.has_classes("Audio/Sink") {
        return property(device, "node.name").map(|_| AudioKind::System);
    }
    if property(device, "device.class").as_deref() == Some("monitor") {
        return Some(AudioKind::System);
    }
    Some(AudioKind::Microphone)
}

impl Found {
    /// A source element that captures this device.
    pub fn source(&self) -> Result<gst::Element> {
        if !self.device.has_classes("Audio/Sink") {
            return self.device.create_element(None).map_err(plugins::backend);
        }
        plugins::require(&["pipewiresrc"])?;
        let source = gst::ElementFactory::make("pipewiresrc")
            .build()
            .map_err(plugins::backend)?;
        let properties = gst::Structure::builder("props")
            .field("stream.capture.sink", "true")
            .field("node.target", &self.info.id)
            .build();
        source.set_property("stream-properties", properties);
        Ok(source)
    }
}

pub fn list() -> Result<Vec<Found>> {
    plugins::init()?;
    let monitor = gst::DeviceMonitor::new();
    for class in ["Audio/Source", "Audio/Sink"] {
        monitor.add_filter(Some(class), None);
    }
    // Never started: without that GStreamer asks the devices directly. GStreamer 1.28 starts
    // monitors on a thread of its own and corrupts memory when they are stopped right away.
    let mut found: Vec<Found> = Vec::new();
    for device in monitor.devices() {
        let Some(kind) = kind(&device) else {
            continue;
        };
        let info = AudioDevice {
            id: id(&device),
            name: device.display_name().into(),
            kind,
        };
        if found.iter().all(|other| other.info.id != info.id) {
            found.push(Found { info, device });
        }
    }
    Ok(found)
}
