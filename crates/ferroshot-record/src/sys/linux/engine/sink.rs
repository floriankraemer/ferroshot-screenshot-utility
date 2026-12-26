//! Hands the encoded streams of the pipeline to the MP4 writer.

use super::plugins;
use super::shared::Shared;
use crate::Result;
use crate::mp4::{Muxer, Packet};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::{AppSink, AppSinkCallbacks};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// The MP4 file, which can only be created once the frame size is known.
pub type Output = Arc<OnceLock<Muxer>>;

/// The end of the video branch. The writer takes Annex B with the parameter sets at each keyframe.
pub const VIDEO: &str = "h264parse config-interval=-1 \
    ! video/x-h264,stream-format=byte-stream,alignment=au \
    ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=3000000000 \
    ! appsink name=video sync=false async=false";

/// The end of the branch of audio track `track`.
pub fn audio(track: usize) -> String {
    format!(
        "aacparse ! audio/mpeg,mpegversion=4,stream-format=raw \
         ! queue ! appsink name=audio{track} sync=false async=false"
    )
}

/// The running time is the recording time; some encoders shift their time stamps and the segment
/// alike.
fn packet(sample: &gst::Sample) -> Option<Packet> {
    let buffer = sample.buffer()?;
    let segment = sample.segment()?.downcast_ref::<gst::ClockTime>()?;
    let at = segment.to_running_time(buffer.pts().or_else(|| buffer.dts())?)?;
    Some(Packet {
        data: buffer.map_readable().ok()?.to_vec(),
        pts: Duration::from_nanos(at.nseconds()),
        keyframe: !buffer.flags().contains(gst::BufferFlags::DELTA_UNIT),
    })
}

fn connect(
    pipeline: &gst::Pipeline,
    name: &str,
    shared: &Arc<Shared>,
    write: impl Fn(Packet) -> Result<()> + Send + 'static,
) -> Result<()> {
    let sink = plugins::element(pipeline, name)?
        .downcast::<AppSink>()
        .map_err(|_| plugins::backend("the output is not an appsink"))?;
    let shared = shared.clone();
    let callbacks = AppSinkCallbacks::builder()
        .new_sample(move |sink| {
            let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
            // What was written before a failure stays intact.
            if shared.failure().is_some() {
                return Err(gst::FlowError::Eos);
            }
            let packet = packet(&sample).ok_or(gst::FlowError::Error)?;
            write(packet).map_err(|error| {
                shared.fail(error);
                gst::FlowError::Eos
            })?;
            Ok(gst::FlowSuccess::Ok)
        })
        .build();
    sink.set_callbacks(callbacks);
    Ok(())
}

pub fn connect_all(
    pipeline: &gst::Pipeline,
    shared: &Arc<Shared>,
    output: &Output,
    audio_tracks: usize,
) -> Result<()> {
    let missing = || plugins::backend("encoded data without a frame size");
    let file = output.clone();
    connect(pipeline, "video", shared, move |packet| {
        let file = file.get().ok_or_else(missing)?;
        file.write_video(&mut vec![packet])
    })?;
    for track in 0..audio_tracks {
        let file = output.clone();
        connect(pipeline, &format!("audio{track}"), shared, move |packet| {
            // Every track starts with the recording and has no gaps, so the writer counts frames.
            let file = file.get().ok_or_else(missing)?;
            file.write_audio(track, &packet.data, Duration::ZERO)
        })?;
    }
    Ok(())
}
