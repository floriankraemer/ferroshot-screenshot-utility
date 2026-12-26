//! Stamps each video frame and lays the effect sprites over it.

use super::plugins;
use super::sprites::Compositor;
use crate::Result;
use crate::effects::{Pixmap, Sprite};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSink;
use gstreamer_video as gst_video;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How the effects get onto a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// `gloverlaycompositor` blends the composition on the GPU.
    Gpu,
    Cpu,
    /// The video stays clean (layer mode).
    None,
}

/// Runs a pipeline whose `anchor` composits onto a black frame that ends in the grey-scale
/// `appsink` named `check`, and looks for a white square drawn there.
pub fn draws_white_square(description: &str) -> bool {
    let Some(mut image) = Pixmap::new(32, 32) else {
        return false;
    };
    image.data_mut().fill(u8::MAX);
    let sprite = Sprite {
        x: 0,
        y: 0,
        image: Arc::new(image),
    };
    let Ok(pipeline) = plugins::parse(description) else {
        return false;
    };
    let drawn = plugins::element(&pipeline, "anchor")
        .and_then(|anchor| {
            decorate(&anchor, Blend::Gpu, move |at| {
                Some((at.unwrap_or_default(), vec![sprite.clone()]))
            })
        })
        .is_ok()
        && pipeline.set_state(gst::State::Playing).is_ok()
        && first_pixel(&pipeline).is_some_and(|pixel| pixel > 128);
    let _ = pipeline.set_state(gst::State::Null);
    drawn
}

fn first_pixel(pipeline: &gst::Pipeline) -> Option<u8> {
    let sink = plugins::element(pipeline, "check").ok()?;
    let sample = sink
        .downcast::<AppSink>()
        .ok()?
        .try_pull_sample(plugins::TRIAL_TIMEOUT)?;
    sample.buffer()?.map_readable().ok()?.first().copied()
}

pub fn clock_time(at: Duration) -> gst::ClockTime {
    gst::ClockTime::from_nseconds(u64::try_from(at.as_nanos()).unwrap_or(u64::MAX))
}

/// The frame size announced by a caps event.
fn frame_size(info: &gst::PadProbeInfo) -> Option<(u32, u32, gst::Caps)> {
    let gst::EventView::Caps(event) = info.event()?.view() else {
        return None;
    };
    let caps = event.caps_owned();
    let shape = caps.structure(0)?;
    let width = u32::try_from(shape.get::<i32>("width").ok()?).ok()?;
    let height = u32::try_from(shape.get::<i32>("height").ok()?).ok()?;
    Some((width, height, caps))
}

/// Calls `on_caps` with the frame size before `element` handles it.
pub fn on_frame_size(
    element: &gst::Element,
    on_caps: impl Fn(u32, u32) + Send + Sync + 'static,
) -> Result<()> {
    let pad = sink_pad(element)?;
    pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
        if let Some((width, height, _)) = frame_size(info) {
            on_caps(width, height);
        }
        gst::PadProbeReturn::Ok
    });
    Ok(())
}

fn sink_pad(element: &gst::Element) -> Result<gst::Pad> {
    element
        .static_pad("sink")
        .ok_or_else(|| plugins::backend("an element has no sink pad"))
}

#[derive(Default)]
struct Painter {
    compositor: Compositor,
    info: Option<gst_video::VideoInfo>,
}

impl Painter {
    fn paint(&mut self, buffer: &mut gst::BufferRef, blend: Blend, sprites: &[Sprite]) {
        let Some(composition) = self.compositor.compose(sprites) else {
            return;
        };
        match (blend, &self.info) {
            (Blend::Gpu, _) => {
                gst_video::VideoOverlayCompositionMeta::add(buffer, &composition);
            }
            (Blend::Cpu, Some(info)) => {
                let frame = gst_video::VideoFrameRef::from_buffer_ref_writable(buffer, info);
                if let Ok(mut frame) = frame {
                    // A failed blend only loses the effects of this frame.
                    let _ = composition.blend(&mut frame);
                }
            }
            _ => {}
        }
    }
}

/// `gloverlaycompositor` only draws when its input caps declare the composition, and no element
/// that can precede it produces such caps.
fn declare_composition(info: &mut gst::PadProbeInfo, caps: &gst::Caps) {
    let mut caps = caps.clone();
    if let Some(features) = caps.make_mut().features_mut(0) {
        features.add("meta:GstVideoOverlayComposition");
    }
    info.data = Some(gst::PadProbeData::Event(gst::event::Caps::new(&caps)));
}

/// Puts a probe on the input of `anchor`. `stamp` gets the frame's current time stamp and returns
/// its new one with the sprites to draw, or `None` to drop the frame.
pub fn decorate(
    anchor: &gst::Element,
    blend: Blend,
    stamp: impl Fn(Option<Duration>) -> Option<(Duration, Vec<Sprite>)> + Send + Sync + 'static,
) -> Result<()> {
    let painter = Mutex::new(Painter::default());
    let kinds = gst::PadProbeType::BUFFER | gst::PadProbeType::EVENT_DOWNSTREAM;
    sink_pad(anchor)?.add_probe(kinds, move |_, info| {
        let Ok(mut painter) = painter.lock() else {
            return gst::PadProbeReturn::Ok;
        };
        if let Some((_, _, caps)) = frame_size(info) {
            painter.info = gst_video::VideoInfo::from_caps(&caps).ok();
            if blend == Blend::Gpu {
                declare_composition(info, &caps);
            }
        }
        let Some(buffer) = info.buffer_mut() else {
            return gst::PadProbeReturn::Ok;
        };
        // Parsed MP4 frames can lack the presentation time; without B-frames it equals the DTS.
        let now = buffer
            .pts()
            .or_else(|| buffer.dts())
            .map(|t| Duration::from_nanos(t.nseconds()));
        let Some((at, sprites)) = stamp(now) else {
            // Taking the buffer and reporting it as handled drops it on every GStreamer version;
            // `Drop` with GStreamer 1.20 releases a buffer twice.
            drop(info.take_buffer());
            return gst::PadProbeReturn::Handled;
        };
        let buffer = buffer.make_mut();
        buffer.set_pts(clock_time(at));
        buffer.set_dts(gst::ClockTime::NONE);
        painter.paint(buffer, blend, &sprites);
        gst::PadProbeReturn::Ok
    });
    Ok(())
}
