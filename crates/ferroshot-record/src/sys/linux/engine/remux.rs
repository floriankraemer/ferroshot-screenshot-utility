//! Copies encoded tracks between MP4 files without re-encoding.

use super::plugins;
use crate::Result;
use gstreamer as gst;
use gstreamer::prelude::*;

/// `h264parse` drops the presentation time of some frames of a fragmented file, which `mp4mux`
/// refuses. The recordings have no B-frames, so it equals the decoding time.
pub fn restore_pts(element: &impl IsA<gst::Element>) -> Result<()> {
    let output = element
        .static_pad("src")
        .ok_or_else(|| plugins::backend("an element has no output"))?;
    output.add_probe(gst::PadProbeType::BUFFER, |_, info| {
        if let Some(buffer) = info.buffer_mut()
            && buffer.pts().is_none()
        {
            let buffer = buffer.make_mut();
            buffer.set_pts(buffer.dts());
        }
        gst::PadProbeReturn::Ok
    });
    Ok(())
}

/// Links a track of a demuxer to the muxer named `mux`.
pub fn copy_track(pipeline: &gst::Pipeline, pad: &gst::Pad) -> Result<()> {
    let parser = if pad.name().starts_with("video") {
        "h264parse"
    } else {
        "aacparse"
    };
    let branch = gst::parse::bin_from_description(
        &format!("queue max-size-time=0 max-size-buffers=0 ! {parser}"),
        true,
    )
    .map_err(plugins::backend)?;
    let mux = plugins::element(pipeline, "mux")?;
    pipeline.add(&branch).map_err(plugins::backend)?;
    branch.link(&mux).map_err(plugins::backend)?;
    branch.sync_state_with_parent().map_err(plugins::backend)?;
    restore_pts(&branch)?;
    let sink = branch
        .static_pad("sink")
        .ok_or_else(|| plugins::backend("a track copy has no input"))?;
    pad.link(&sink).map_err(plugins::backend)?;
    Ok(())
}

/// Copies every demuxer pad that `wanted` accepts, as it appears.
pub fn copy_on_demand(
    pipeline: &gst::Pipeline,
    wanted: impl Fn(&str) -> bool + Send + Sync + 'static,
) -> Result<()> {
    let weak = pipeline.downgrade();
    plugins::element(pipeline, "demux")?.connect_pad_added(move |_, pad| {
        let Some(pipeline) = weak.upgrade() else {
            return;
        };
        if wanted(&pad.name())
            && let Err(error) = copy_track(&pipeline, pad)
        {
            let message = error.to_string();
            gst::element_error!(pipeline, gst::CoreError::Failed, ["{message}"]);
        }
    });
    Ok(())
}
