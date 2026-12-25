//! One running recording: the pipeline, its worker threads and the orderly end.

use super::audio::{self, Audio};
use super::codecs::{self, Choice, Encoder};
use super::shared::{Setup, Shared};
use super::source::{Session, Source};
use super::video::Blend;
use super::{evdev_input, plugins, remux, video, x11_input};
use crate::{
    RecordError, RecorderEvent, Recording, RecordingRequest, RecordingSettings, Result, Summary,
};
use ferroshot_core::settings::recording::EffectsMode;
use gstreamer as gst;
use gstreamer::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use std::time::Duration;

const FINALIZE_TIMEOUT: gst::ClockTime = gst::ClockTime::from_seconds(10);
const TICK: Duration = Duration::from_millis(20);
/// Frames waiting for the encoder before the oldest is dropped.
const INTAKE_FRAMES: u32 = 3;

struct Running {
    shared: Arc<Shared>,
    pipeline: gst::Pipeline,
    /// Kept until the end: on Wayland it owns the portal session.
    source: Source,
    workers: Vec<JoinHandle<()>>,
    /// Mixes the audio and watches the pipeline; returns the audio to close it.
    keeper: Option<JoinHandle<Audio>>,
    output: PathBuf,
}

pub struct GstRecording(Option<Running>);

/// Refuses what this session cannot do, before any dialog appears.
fn check(settings: &RecordingSettings) -> Result<Session> {
    let session = Session::require()?;
    if session == Session::Wayland && settings.keys.show && !settings.wayland_input_access {
        return Err(RecordError::Unsupported(
            "showing keys on Wayland needs the input access opt-in".into(),
        ));
    }
    Ok(session)
}

fn description(
    source: &Source,
    settings: &RecordingSettings,
    encoder: Encoder,
    blend: Blend,
    audio_tracks: usize,
) -> Result<String> {
    let audio = if audio_tracks == 0 {
        String::new()
    } else {
        audio::branches(audio_tracks, &codecs::aac()?)
    };
    Ok(format!(
        "{source} ! queue name=intake leaky=downstream max-size-buffers={INTAKE_FRAMES} \
         max-size-bytes=0 max-size-time=0 ! {stage} ! {encoder} name=enc ! h264parse \
         ! queue max-size-buffers=0 max-size-bytes=0 max-size-time=3000000000 ! mux. \
         mp4mux name=mux fragment-duration=1000 streamable=true \
         ! filesink name=out sync=false async=false{audio}",
        source = source.description(settings.fps),
        stage = codecs::stage(blend, encoder),
        encoder = encoder.element(),
    ))
}

/// Connects the probes that need the running state: frame size, frame stamps and drop counting.
fn connect(
    pipeline: &gst::Pipeline,
    source: &Source,
    shared: &Arc<Shared>,
    encoder: Encoder,
    blend: Blend,
) -> Result<()> {
    let anchor = plugins::element(pipeline, "anchor")?;
    let encoder_element = plugins::element(pipeline, "enc")?;
    let crop = pipeline.by_name("crop");
    let sized = crop.clone().unwrap_or_else(|| anchor.clone());
    let fps = shared.settings().fps;
    let geometry_of = source.geometry_fn();
    let target = shared.clone();
    video::on_frame_size(&sized, move |width, height| {
        let (cut, geometry) = match geometry_of((width, height)) {
            Ok(found) => found,
            Err(error) => return target.fail(error),
        };
        if let Some(crop) = &crop {
            for (side, pixels) in [
                ("left", cut.left),
                ("top", cut.top),
                ("right", cut.right),
                ("bottom", cut.bottom),
            ] {
                crop.set_property(side, i32::try_from(pixels).unwrap_or(0));
            }
        }
        encoder.set_bitrate(&encoder_element, geometry.width, geometry.height, fps);
        target.configure(geometry);
    })?;
    let stamped = shared.clone();
    video::decorate(&anchor, blend, move |_| stamped.frame())?;
    let dropping = shared.clone();
    plugins::element(pipeline, "intake")?.connect("overrun", false, move |_| {
        dropping.add_dropped();
        None
    });
    Ok(())
}

/// Clicks and keys, where the session allows it.
fn input_worker(session: Session, shared: &Arc<Shared>) -> Result<Option<JoinHandle<()>>> {
    let settings = shared.settings();
    let wanted = settings.keys.show
        || settings.cursor.click_animation
        || settings.cursor.click_sound
        || shared.layered();
    match session {
        _ if !wanted => Ok(None),
        Session::X11 => x11_input::spawn(shared).map(Some),
        Session::Wayland if settings.wayland_input_access => evdev_input::spawn(shared).map(Some),
        Session::Wayland => Ok(None),
    }
}

fn pipeline_error(pipeline: &gst::Pipeline) -> Option<RecordError> {
    let message = pipeline.bus()?.pop_filtered(&[gst::MessageType::Error])?;
    let gst::MessageView::Error(error) = message.view() else {
        return None;
    };
    Some(plugins::backend(error.error()))
}

fn keep(mut audio: Audio, pipeline: gst::Pipeline, shared: Arc<Shared>) -> JoinHandle<Audio> {
    thread::spawn(move || {
        let mut reported = 0;
        while !shared.stopping() {
            audio.pump(&shared);
            if let Some(error) = pipeline_error(&pipeline) {
                shared.fail(error);
            }
            let dropped = shared.dropped();
            if dropped != reported {
                reported = dropped;
                shared.send(RecorderEvent::DroppedFrames(dropped));
            }
            thread::sleep(TICK);
        }
        audio
    })
}

impl Running {
    /// Everything that can fail after the pipeline exists; the caller tears down on error.
    fn launch(&mut self, session: Session, mixer: audio::SharedMixer) -> Result<()> {
        let audio = Audio::start(mixer, &self.pipeline, &self.shared)?;
        let worker = input_worker(session, &self.shared)?;
        self.workers.extend(worker);
        self.pipeline.set_state(gst::State::Playing).map_err(|_| {
            pipeline_error(&self.pipeline)
                .unwrap_or_else(|| plugins::backend("the pipeline does not start"))
        })?;
        let feeders = self.source.spawn(&self.pipeline, &self.shared)?;
        self.workers.extend(feeders);
        self.keeper = Some(keep(audio, self.pipeline.clone(), self.shared.clone()));
        Ok(())
    }

    fn join(&mut self) -> Option<Audio> {
        self.shared.stopping.store(true, Ordering::Relaxed);
        for worker in self.workers.drain(..) {
            // A panic aborts the process in release builds, so there is nothing to recover.
            let _ = worker.join();
        }
        self.keeper.take()?.join().ok()
    }

    /// Ends both streams and waits until the muxer has written its last fragment.
    fn finalize(mut self) -> Result<Summary> {
        let audio = self.join();
        let end = self.shared.end();
        if let Some(audio) = audio {
            audio.finish(end);
        }
        if let Some(source) = self.pipeline.by_name("source") {
            source.send_event(gst::event::Eos::new());
        }
        let complete = plugins::finished(&self.pipeline, FINALIZE_TIMEOUT);
        let _ = self.pipeline.set_state(gst::State::Null);
        let totals = self.shared.finish()?;
        let failure = self.shared.failure();
        if totals.frames == 0 {
            let _ = std::fs::remove_file(&self.output);
            return Err(failure.unwrap_or_else(|| plugins::backend("no video frame was captured")));
        }
        if !complete && failure.is_none() {
            return Err(plugins::backend("the file could not be finalised"));
        }
        // A failure here keeps the fragmented file, which still holds the whole recording.
        let _ = remux::defragment(&self.output);
        Ok(Summary {
            path: self.output.clone(),
            project: totals.project,
            duration: totals.duration,
            frames: totals.frames,
            dropped: totals.dropped,
        })
    }

    fn abort(mut self) {
        let _ = self.join();
        let _ = self.pipeline.set_state(gst::State::Null);
        let _ = std::fs::remove_file(&self.output);
        if self.shared.settings().effects_mode == EffectsMode::SeparateLayer {
            let _ = std::fs::remove_file(crate::project::path_for(&self.output));
        }
    }
}

fn create_parent(output: &Path) -> Result<()> {
    if let Some(dir) = output.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    Ok(())
}

pub fn start(request: RecordingRequest, events: Sender<RecorderEvent>) -> Result<GstRecording> {
    plugins::init()?;
    let settings = request.settings;
    let session = check(&settings)?;
    let Choice { encoder, gpu_blend } = codecs::video()?;
    let blend = match settings.effects_mode {
        EffectsMode::SeparateLayer => Blend::None,
        EffectsMode::BurnedIn if gpu_blend => Blend::Gpu,
        EffectsMode::BurnedIn => Blend::Cpu,
    };
    let mixer = audio::mixer(&settings);
    let tracks = audio::track_count(&mixer);
    create_parent(&request.output)?;
    let source = Source::open(request.target, request.include_pointer)?;
    let description = description(&source, &settings, encoder, blend, tracks)?;
    let pipeline = plugins::parse(&description)?;
    plugins::element(&pipeline, "out")?.set_property("location", &request.output);
    encoder.prepare(&plugins::element(&pipeline, "enc")?, settings.fps);
    let shared = Shared::new(
        Setup {
            include_pointer: request.include_pointer,
            draws_pointer: source.draws_pointer(),
            output: request.output.clone(),
            settings,
        },
        events,
    );
    connect(&pipeline, &source, &shared, encoder, blend)?;
    let mut running = Running {
        shared: shared.clone(),
        pipeline,
        source,
        workers: Vec::new(),
        keeper: None,
        output: request.output,
    };
    if let Err(error) = running.launch(session, mixer) {
        running.abort();
        return Err(error);
    }
    shared.send(RecorderEvent::Started);
    if !encoder.is_hardware() {
        shared.send(RecorderEvent::SoftwareEncoder);
    }
    Ok(GstRecording(Some(running)))
}

impl Recording for GstRecording {
    fn pause(&mut self) {
        if let Some(running) = &self.0 {
            running.shared.pause();
        }
    }

    fn resume(&mut self) {
        if let Some(running) = &self.0 {
            running.shared.resume();
        }
    }

    fn set_keys_visible(&mut self, visible: bool) {
        if let Some(running) = &self.0 {
            running.shared.set_keys_visible(visible);
        }
    }

    fn stop(mut self: Box<Self>) -> Result<Summary> {
        self.0
            .take()
            .ok_or_else(|| plugins::backend("the recording has already ended"))?
            .finalize()
    }
}

impl Drop for GstRecording {
    /// A recording that is dropped without `stop` still leaves a complete file.
    fn drop(&mut self) {
        if let Some(running) = self.0.take() {
            let _ = running.finalize();
        }
    }
}
