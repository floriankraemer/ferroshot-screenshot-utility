//! Draws the events of a layer-mode recording into a new video. The audio is copied unchanged.

use super::codecs::{self, Choice};
use super::video::{self, Blend};
use super::{plugins, remux};
use crate::effects::{Renderer, Sprite};
use crate::project::{Entry, Header, Project};
use crate::{ExportRequest, RecordError, RecorderEvent, Rect, Result};
use gstreamer as gst;
use gstreamer::prelude::*;
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::time::Duration;

const PROGRESS_STEP: gst::ClockTime = gst::ClockTime::from_mseconds(100);

fn entry_time(entry: &Entry) -> Duration {
    match entry {
        Entry::Input(event) => event.at,
        Entry::Pointer { at, .. } => *at,
    }
}

/// Feeds the renderer with the entries up to the time of each frame.
struct Replay {
    renderer: Renderer,
    entries: std::iter::Peekable<std::vec::IntoIter<Entry>>,
}

impl Replay {
    fn new(request: &ExportRequest, header: Header, mut entries: Vec<Entry>) -> Self {
        entries.sort_by_key(entry_time);
        let frame = Rect::new(0, 0, header.width, header.height);
        let settings = &request.settings;
        Self {
            renderer: Renderer::new(settings.cursor, settings.keys, frame, header.scale),
            entries: entries.into_iter().peekable(),
        }
    }

    fn sprites(&mut self, at: Duration) -> Vec<Sprite> {
        while let Some(entry) = self.entries.next_if(|entry| entry_time(entry) <= at) {
            match entry {
                Entry::Input(event) => self.renderer.handle(&event),
                Entry::Pointer { image, .. } => self.renderer.set_pointer_image(image),
            }
        }
        self.renderer.sprites(at)
    }
}

fn build(request: &ExportRequest, header: Header, entries: Vec<Entry>) -> Result<gst::Pipeline> {
    let Choice { encoder, gpu_blend } = codecs::video()?;
    plugins::require(&["qtdemux", "aacparse"])?;
    let blend = if gpu_blend { Blend::Gpu } else { Blend::Cpu };
    let pipeline = plugins::parse(&format!(
        "filesrc name=in ! qtdemux name=demux demux.video_0 ! queue ! h264parse ! decodebin \
         ! {stage} ! {element} name=enc ! h264parse ! identity name=parsed ! queue ! mux. \
         mp4mux name=mux faststart=true ! filesink name=out",
        stage = codecs::stage(blend, encoder),
        element = encoder.element(),
    ))?;
    plugins::element(&pipeline, "in")?.set_property("location", &request.video);
    plugins::element(&pipeline, "out")?.set_property("location", &request.output);
    remux::restore_pts(&plugins::element(&pipeline, "parsed")?)?;
    let size = (header.width, header.height);
    let element = plugins::element(&pipeline, "enc")?;
    encoder.prepare(&element, header.fps);
    encoder.set_bitrate(&element, size.0, size.1, header.fps);
    let replay = Mutex::new(Replay::new(request, header, entries));
    let anchor = plugins::element(&pipeline, "anchor")?;
    video::decorate(&anchor, blend, move |pts| {
        let at = pts.unwrap_or_default();
        let sprites = replay.lock().ok()?.sprites(at);
        Some((at, sprites))
    })?;
    // The video pad is linked by the description above, to the decoder.
    remux::copy_on_demand(&pipeline, |pad| pad.starts_with("audio"))?;
    Ok(pipeline)
}

fn progress(pipeline: &gst::Pipeline) -> Option<f32> {
    let position = pipeline.query_position::<gst::ClockTime>()?;
    let duration = pipeline.query_duration::<gst::ClockTime>()?;
    let part = position.nseconds() as f32 / duration.nseconds().max(1) as f32;
    Some(part.clamp(0.0, 1.0))
}

fn run_to_end(pipeline: &gst::Pipeline, events: &Sender<RecorderEvent>) -> Result<()> {
    let bus = pipeline
        .bus()
        .ok_or_else(|| plugins::backend("the pipeline has no bus"))?;
    let failed = |_| plugins::backend("the export does not start");
    pipeline.set_state(gst::State::Playing).map_err(failed)?;
    let wanted = [gst::MessageType::Eos, gst::MessageType::Error];
    loop {
        let Some(message) = bus.timed_pop_filtered(PROGRESS_STEP, &wanted) else {
            if let Some(part) = progress(pipeline) {
                // A closed receiver is allowed by the contract.
                let _ = events.send(RecorderEvent::ExportProgress(part));
            }
            continue;
        };
        let gst::MessageView::Error(error) = message.view() else {
            let _ = events.send(RecorderEvent::ExportProgress(1.0));
            return Ok(());
        };
        return Err(plugins::backend(error.error()));
    }
}

pub fn run(request: &ExportRequest, events: &Sender<RecorderEvent>) -> Result<()> {
    plugins::init()?;
    if request.output == request.video || request.output == request.project {
        return Err(RecordError::Io(
            "the export must not overwrite the recording".into(),
        ));
    }
    if !request.video.is_file() {
        return Err(RecordError::Io("the recording does not exist".into()));
    }
    let Project { header, entries } = Project::read(&request.project)?;
    let pipeline = build(request, header, entries)?;
    let result = run_to_end(&pipeline, events);
    let _ = pipeline.set_state(gst::State::Null);
    if result.is_err() {
        let _ = std::fs::remove_file(&request.output);
    }
    result
}
