//! One running recording: the pipeline, its worker threads and the orderly end.

use super::area::Crop;
use super::audio::{self, Audio};
use super::codecs::{self, Choice, Encoder, Keyframes};
use super::devices::Found;
use super::shared::{self, Geometry, Setup, Shared};
use super::sink::{self, Output};
use super::source::{Session, Source};
use super::video::Blend;
use super::{evdev_input, plugins, video, x11_input};
use crate::audio::Mixer;
use crate::mp4::{AudioConfig, Muxer, VideoConfig};
use crate::{
    InputAccess, RecordError, RecorderEvent, Recording, RecordingRequest, RecordingSettings,
    Result, Summary,
};
use ferroshot_core::settings::recording::EffectsMode;
use gstreamer as gst;
use gstreamer::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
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
    file: Output,
}

pub struct GstRecording(Option<Running>);

fn description(
    source: &Source,
    settings: &RecordingSettings,
    encoder: Encoder,
    blend: Blend,
    audio: &str,
) -> String {
    format!(
        "{source} ! queue name=intake leaky=downstream max-size-buffers={INTAKE_FRAMES} \
         max-size-bytes=0 max-size-time=0 ! {stage} ! {encoder} name=enc ! {end}{audio}",
        source = source.description(settings.fps),
        stage = codecs::stage(blend, encoder),
        encoder = encoder.element(),
        end = sink::VIDEO,
    )
}

/// Reacts to the frame size: places the crop, sets the bitrate and creates the files.
struct Sizing {
    encoder: Encoder,
    element: gst::Element,
    crop: Option<gst::Element>,
    scale: Option<gst::Element>,
    shared: Arc<Shared>,
    file: Output,
    path: PathBuf,
    audio: Vec<AudioConfig>,
}

impl Sizing {
    fn cut(&self, area: Crop) {
        let Some(crop) = &self.crop else {
            return;
        };
        for (side, pixels) in [
            ("left", area.left),
            ("top", area.top),
            ("right", area.right),
            ("bottom", area.bottom),
        ] {
            crop.set_property(side, i32::try_from(pixels).unwrap_or(0));
        }
    }

    fn apply(&self, area: Crop, geometry: Geometry) -> Result<()> {
        self.cut(area);
        if self.shared.configured() {
            // The size of a video is fixed: later frames are scaled to it where that is possible.
            let fits = self.scale.is_some() || self.shared.fits(geometry);
            return fits.then_some(()).ok_or(RecordError::ScreenChanged);
        }
        let Geometry { width, height, .. } = geometry;
        let fps = self.shared.settings().fps;
        if let Some(scale) = &self.scale {
            let caps = gst::Caps::builder("video/x-raw")
                .field("width", width as i32)
                .field("height", height as i32)
                .build();
            scale.set_property("caps", caps);
        }
        self.encoder.set_bitrate(&self.element, width, height, fps);
        let video = VideoConfig { width, height, fps };
        let file = Muxer::create(&self.path, video, self.audio.clone())?;
        // Set only here, on the first size.
        let _ = self.file.set(file);
        self.shared.configure(geometry);
        Ok(())
    }
}

/// Connects the probes that need the running state: frame size, frame stamps and drop counting.
fn connect(pipeline: &gst::Pipeline, source: &Source, sizing: Sizing, blend: Blend) -> Result<()> {
    let shared = sizing.shared.clone();
    let anchor = plugins::element(pipeline, "anchor")?;
    let sized = sizing.crop.clone().unwrap_or_else(|| anchor.clone());
    let geometry_of = source.geometry_fn();
    video::on_frame_size(&sized, move |width, height| {
        let applied =
            geometry_of((width, height)).and_then(|(area, geometry)| sizing.apply(area, geometry));
        if let Err(error) = applied {
            sizing.shared.fail(error);
        }
    })?;
    let stamped = shared.clone();
    let keyframes = Mutex::new(Keyframes::new(plugins::element(pipeline, "enc")?));
    // X11 frames carry the time they were grabbed at; PipeWire ones count from another start.
    let grabbed = matches!(source, Source::X11(_));
    video::decorate(&anchor, blend, move |pts| {
        let frame = stamped.frame(pts.filter(|_| grabbed).unwrap_or_else(shared::now))?;
        keyframes.lock().ok()?.request(frame.0);
        Some(frame)
    })?;
    plugins::element(pipeline, "intake")?.connect("overrun", false, move |_| {
        shared.add_dropped();
        None
    });
    Ok(())
}

/// Clicks and keys, where the session allows it. A recording without them is better than none.
fn input_worker(session: Session, shared: &Arc<Shared>) -> Option<JoinHandle<()>> {
    let settings = shared.settings();
    let wanted = settings.keys.show
        || settings.cursor.click_animation
        || settings.cursor.click_sound
        || shared.layered();
    if !wanted {
        return None;
    }
    let (worker, access) = match session {
        Session::X11 => match x11_input::spawn(shared) {
            Ok(worker) => (Some(worker), InputAccess::Available),
            Err(_) => (None, InputAccess::Unavailable),
        },
        Session::Wayland if settings.wayland_input_access => evdev_input::spawn(shared),
        Session::Wayland => (None, InputAccess::NeedsOptIn),
    };
    if access != InputAccess::Available {
        shared.send(RecorderEvent::InputMissing(access));
    }
    worker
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
            if shared.failure().is_none() {
                audio.pump(&shared);
            }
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
    fn launch(&mut self, session: Session, mixer: Mixer, devices: &[Found]) -> Result<()> {
        let audio = Audio::start(mixer, devices, &self.pipeline, &self.shared)?;
        self.workers.extend(input_worker(session, &self.shared));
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

    /// Ends the streams and waits until the encoders have delivered everything.
    fn drain(&self, audio: Option<Audio>, end: Duration) {
        // A broken pipeline never reports its end. What was written so far is kept.
        if self.shared.failure().is_some() {
            return;
        }
        if let Some(audio) = audio {
            audio.finish(&self.shared, end);
        }
        if let Some(source) = self.pipeline.by_name("source") {
            source.send_event(gst::event::Eos::new());
        }
        if !plugins::finished(&self.pipeline, FINALIZE_TIMEOUT) {
            self.shared
                .fail(plugins::backend("the encoder did not finish"));
        }
    }

    fn finalize(mut self) -> Result<Summary> {
        // The last frame and the rest of the audio need a running clock.
        self.shared.resume();
        let end = self.shared.end();
        let audio = self.join();
        self.drain(audio, end);
        let _ = self.pipeline.set_state(gst::State::Null);
        let totals = self.shared.finish()?;
        let written = match self.file.get() {
            Some(file) if totals.frames > 0 => file.finish(),
            _ => Err(plugins::backend("no video frame was captured")),
        };
        if let Err(error) = written {
            if totals.frames == 0 {
                self.discard();
            }
            return Err(self.shared.failure().unwrap_or(error));
        }
        Ok(Summary {
            path: self.output.clone(),
            project: totals.project,
            duration: totals.duration,
            frames: totals.frames,
            dropped: totals.dropped,
        })
    }

    /// Removes the files of a recording that never began.
    fn discard(&self) {
        let _ = std::fs::remove_file(&self.output);
        if self.shared.layered() {
            let _ = std::fs::remove_file(crate::project::path_for(&self.output));
        }
    }

    fn abort(mut self) {
        let _ = self.join();
        let _ = self.pipeline.set_state(gst::State::Null);
        self.discard();
    }
}

/// The file is created early, so that a folder that cannot be written fails before any dialog.
fn create_file(output: &Path) -> Result<()> {
    if let Some(dir) = output.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::File::create(output)?;
    Ok(())
}

fn blend(settings: &RecordingSettings, gpu: bool) -> Blend {
    match settings.effects_mode {
        EffectsMode::SeparateLayer => Blend::None,
        EffectsMode::BurnedIn if gpu => Blend::Gpu,
        EffectsMode::BurnedIn => Blend::Cpu,
    }
}

pub fn start(request: RecordingRequest, events: Sender<RecorderEvent>) -> Result<GstRecording> {
    plugins::init()?;
    let session = Session::require()?;
    let Choice { encoder, gpu_blend } = codecs::video()?;
    create_file(&request.output)?;
    let running = assemble(&request, events, session, (encoder, gpu_blend))
        .inspect_err(|_| drop(std::fs::remove_file(&request.output)))?;
    running.shared.send(RecorderEvent::Started);
    if !encoder.is_hardware() {
        running.shared.send(RecorderEvent::SoftwareEncoder);
    }
    Ok(GstRecording(Some(running)))
}

/// The mixer and the pipeline branches of its tracks.
fn audio_side(settings: &RecordingSettings) -> Result<(Mixer, String)> {
    let mixer = audio::mixer(settings);
    let tracks = mixer.tracks().len();
    if tracks == 0 {
        return Ok((mixer, String::new()));
    }
    let aac = codecs::aac()?;
    let branches = audio::branches(tracks, &aac.description);
    Ok((mixer.without_first(aac.priming), branches))
}

fn assemble(
    request: &RecordingRequest,
    events: Sender<RecorderEvent>,
    session: Session,
    (encoder, gpu_blend): (Encoder, bool),
) -> Result<Running> {
    let settings = &request.settings;
    let blend = blend(settings, gpu_blend);
    let (mixer, branches) = audio_side(settings)?;
    let source = Source::open(session, request)?;
    let pipeline = plugins::parse(&description(&source, settings, encoder, blend, &branches))?;
    let element = plugins::element(&pipeline, "enc")?;
    encoder.prepare(&element, settings.fps);
    let shared = Shared::new(
        Setup {
            include_pointer: request.include_pointer,
            draws_pointer: source.draws_pointer(),
            output: request.output.clone(),
            settings: settings.clone(),
        },
        events,
    );
    let devices = audio::found(settings);
    let infos: Vec<_> = devices.iter().map(|d| d.info.clone()).collect();
    let file = Output::default();
    let sizing = Sizing {
        encoder,
        element,
        crop: pipeline.by_name("crop"),
        scale: pipeline.by_name("size"),
        shared: shared.clone(),
        file: file.clone(),
        path: request.output.clone(),
        audio: mixer.track_configs(&settings.audio.devices, &infos),
    };
    connect(&pipeline, &source, sizing, blend)?;
    sink::connect_all(&pipeline, &shared, &file, mixer.tracks().len())?;
    let mut running = Running {
        shared,
        pipeline,
        source,
        workers: Vec::new(),
        keeper: None,
        output: request.output.clone(),
        file,
    };
    if let Err(error) = running.launch(session, mixer, &devices) {
        running.abort();
        return Err(error);
    }
    Ok(running)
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

#[cfg(test)]
mod tests {
    use super::super::area;
    use super::*;
    use gstreamer_app::{AppSink, AppSrc};

    /// The part of the Wayland pipeline that handles a window, without the portal.
    fn window_pipeline(output: &Path) -> gst::Pipeline {
        let pipeline = plugins::parse(
            "appsrc name=source format=time ! videoconvert ! videocrop name=crop ! videoscale \
             ! capsfilter name=size ! appsink name=out sync=false",
        )
        .unwrap();
        let settings = RecordingSettings::default();
        let setup = Setup {
            settings,
            include_pointer: false,
            draws_pointer: false,
            output: output.into(),
        };
        let sizing = Sizing {
            encoder: Encoder::X264,
            element: gst::ElementFactory::make("identity").build().unwrap(),
            crop: pipeline.by_name("crop"),
            scale: pipeline.by_name("size"),
            shared: Shared::new(setup, std::sync::mpsc::channel().0),
            file: Output::default(),
            path: output.into(),
            audio: Vec::new(),
        };
        let crop = sizing.crop.clone().unwrap();
        video::on_frame_size(&crop, move |width, height| {
            let (area, scale) = area::crop((width, height), None, None).unwrap();
            let geometry = Geometry {
                width: width - area.left - area.right,
                height: height - area.top - area.bottom,
                scale,
                origin: crate::Point::default(),
            };
            sizing.apply(area, geometry).unwrap();
        })
        .unwrap();
        pipeline
    }

    #[test]
    fn a_resized_window_keeps_the_size_of_the_video() {
        plugins::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let pipeline = window_pipeline(&dir.path().join("a.mp4"));
        let source = plugins::element(&pipeline, "source").unwrap();
        let source = source.downcast::<AppSrc>().unwrap();
        let sink = plugins::element(&pipeline, "out").unwrap();
        let sink = sink.downcast::<AppSink>().unwrap();
        pipeline.set_state(gst::State::Playing).unwrap();
        for (index, (width, height)) in [(201, 101), (320, 240), (64, 64)].into_iter().enumerate() {
            let caps = gst::Caps::builder("video/x-raw")
                .field("format", "BGRx")
                .field("width", width)
                .field("height", height)
                .field("framerate", gst::Fraction::new(30, 1))
                .build();
            let mut buffer = gst::Buffer::from_mut_slice(vec![0_u8; (width * height * 4) as usize]);
            let at = gst::ClockTime::from_mseconds(index as u64 * 33);
            buffer.get_mut().unwrap().set_pts(at);
            let sample = gst::Sample::builder().caps(&caps).buffer(&buffer).build();
            source.push_sample(&sample).unwrap();
            let shown = sink.pull_sample().unwrap();
            let shape = shown.caps().unwrap().structure(0).unwrap();
            let size = (shape.get::<i32>("width"), shape.get::<i32>("height"));
            assert_eq!(size, (Ok(200), Ok(100)));
        }
        pipeline.set_state(gst::State::Null).unwrap();
    }
}
