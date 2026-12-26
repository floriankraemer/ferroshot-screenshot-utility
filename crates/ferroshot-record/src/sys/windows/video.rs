//! The video thread of a recording: once per frame interval it takes the newest screen content,
//! draws the effects and encodes, if anything changed.

use super::audio::{self, AudioThread};
use super::capture::Capture;
use super::compose::Placement;
use super::d3d::Gpu;
use super::encoder::Config;
use super::inputs::{Inputs, Mapping};
use super::pipeline::Pipeline;
use super::shared::Shared;
use super::stats::Stage;
use super::target::{self, Source};
use crate::audio::Mixer;
use crate::effects::{self, Sprite};
use crate::mp4::{Muxer, Packet, VideoConfig};
use crate::project::{Header, VERSION};
use crate::{RecordError, RecorderEvent, RecordingRequest, Result, Summary};
use ferroshot_core::settings::recording::EffectsMode;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// A still screen is re-encoded this often, which keeps the file and its fragments current.
const HEARTBEAT: Duration = Duration::from_millis(500);
const MINIMUM_SIZE: u32 = 64;
/// Hardware H.264 encoders take no more than this; larger screens are scaled down.
const MAXIMUM_SIZE: u32 = 4096;
/// How long the last frame may wait for a busy encoder.
const LAST_FRAME_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Progress {
    has_source: bool,
    /// The newest content has not been encoded yet.
    dirty: bool,
    sprites: Vec<Sprite>,
    last: Option<Duration>,
    frames: u64,
    dropped: u64,
    reported: u64,
    reported_at: Option<Instant>,
}

pub(super) struct Video {
    shared: Arc<Shared>,
    events: Sender<RecorderEvent>,
    source: Source,
    capture: Capture,
    pipeline: Pipeline,
    inputs: Inputs,
    muxer: Muxer,
    audio: Option<AudioThread>,
    output: PathBuf,
    interval: Duration,
    packets: Vec<Packet>,
    progress: Progress,
}

impl Video {
    pub(super) fn open(
        request: &RecordingRequest,
        shared: Arc<Shared>,
        events: Sender<RecorderEvent>,
    ) -> Result<Self> {
        let gpu = Gpu::new()?;
        let source = target::resolve(request.target)?;
        let layered = request.settings.effects_mode == EffectsMode::SeparateLayer;
        let capture = Capture::start(&gpu, &source.item, request.include_pointer && !layered)?;
        let (width, height, zoom) = video_size(&source, &capture)?;
        let fps = request.settings.fps;
        let pipeline = Pipeline::new(&gpu, Config { width, height, fps })?;
        if !pipeline.encoder.is_hardware() {
            let _ = events.send(RecorderEvent::SoftwareEncoder);
        }
        let header = Header {
            version: VERSION,
            width,
            height,
            fps,
            scale: source.scale * zoom,
        };
        let (muxer, audio) = open_output(request, header, &shared, &events)?;
        let inputs = Inputs::open(request, header, mapping(&source, &pipeline))
            .inspect_err(|_| discard(&request.output))?;
        Ok(Self {
            shared,
            events,
            source,
            capture,
            pipeline,
            inputs,
            muxer,
            audio,
            output: request.output.clone(),
            interval: Duration::from_secs(1) / fps.max(1),
            packets: Vec::new(),
            progress: Progress::default(),
        })
    }

    /// Records until a stop is requested, then finalizes the files.
    pub(super) fn run(mut self) -> Result<Summary> {
        if let Err(err) = self.inputs.locate(&self.shared) {
            self.fail(err);
            return self.finish();
        }
        let mut next = Instant::now();
        while !self.shared.stop_requested() {
            if let Err(err) = self.tick() {
                self.fail(err);
                break;
            }
            next = (next + self.interval).max(Instant::now());
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
        self.finish()
    }

    fn fail(&self, err: RecordError) {
        let _ = self.events.send(RecorderEvent::Failed(err));
    }

    fn tick(&mut self) -> Result<()> {
        let changed = self.take_frame()?;
        let mapping = mapping(&self.source, &self.pipeline);
        self.inputs
            .drain(&self.shared, mapping, self.audio.as_ref())?;
        let (paused, position) = {
            let clock = self.shared.clock();
            (clock.is_paused(), clock.length())
        };
        self.progress.dirty |= changed;
        if paused || !self.progress.has_source {
            return Ok(());
        }
        self.inputs.watch_pointer(position)?;
        let (inputs, stats) = (&mut self.inputs, &mut self.pipeline.stats);
        let sprites = stats.time(Stage::Effects, || inputs.sprites(position));
        let due = self
            .progress
            .last
            .is_none_or(|last| position >= last + HEARTBEAT);
        if self.progress.dirty || due || !effects::unchanged(&sprites, &self.progress.sprites) {
            self.encode(sprites, position)?;
        }
        self.report_drops();
        Ok(())
    }

    /// Copies the newest screen content, if there is some.
    fn take_frame(&mut self) -> Result<bool> {
        if let Some(window) = self.source.window {
            if !target::window_exists(window) {
                return Err(RecordError::WindowClosed);
            }
            self.source.origin = target::window_origin(window).unwrap_or(self.source.origin);
        }
        let (capture, crop) = (&mut self.capture, self.source.crop);
        let (stats, compositor) = (&mut self.pipeline.stats, &mut self.pipeline.compositor);
        let taken = stats.time(Stage::Capture, || {
            let Some(frame) = capture.latest()? else {
                return Ok(false);
            };
            let area = crop.map_or((0, 0, frame.width, frame.height), |c| {
                (c.x as u32, c.y as u32, c.w, c.h)
            });
            // The monitor shrank below the recorded region: keep the last picture.
            if area.0 + area.2 > frame.width || area.1 + area.3 > frame.height {
                return Ok(false);
            }
            compositor.set_source(&frame.texture, area)?;
            Ok::<_, RecordError>(true)
        })?;
        self.progress.has_source |= taken;
        Ok(taken)
    }

    fn encode(&mut self, sprites: Vec<Sprite>, position: Duration) -> Result<bool> {
        // The video starts at time zero even if the first screen content came a little later.
        let pts = match self.progress.last {
            Some(last) => position.max(last + Duration::from_micros(100)),
            None => Duration::ZERO,
        };
        let taken = self.pipeline.emit(&sprites, pts, &mut self.packets)?;
        if taken {
            self.progress.dirty = false;
            self.progress.last = Some(pts);
            self.progress.sprites = sprites;
            self.progress.frames += 1;
        } else {
            self.progress.dirty = true;
            // A hardware encoder is not ready at once; nothing is lost before the first frame.
            self.progress.dropped += u64::from(self.progress.last.is_some());
        }
        let (muxer, packets) = (&self.muxer, &mut self.packets);
        self.pipeline
            .stats
            .time(Stage::Write, || muxer.write_video(packets))?;
        Ok(taken)
    }

    fn report_drops(&mut self) {
        let progress = &mut self.progress;
        let recently = progress
            .reported_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1));
        if progress.dropped == progress.reported || recently {
            return;
        }
        progress.reported = progress.dropped;
        progress.reported_at = Some(Instant::now());
        let _ = self
            .events
            .send(RecorderEvent::DroppedFrames(progress.dropped));
    }

    /// Shows the last content until the moment of the stop.
    fn last_frame(&mut self, length: Duration) -> Result<()> {
        if !self.progress.has_source {
            return Ok(());
        }
        let end = length.saturating_sub(self.interval);
        if self.progress.last.is_some_and(|last| last >= end) {
            return Ok(());
        }
        let sprites = self.inputs.sprites(end);
        let deadline = Instant::now() + LAST_FRAME_TIMEOUT;
        // Waiting for the encoder here drops nothing.
        let dropped = self.progress.dropped;
        while !self.encode(sprites.clone(), end)? && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
        self.progress.dropped = dropped;
        Ok(())
    }

    /// Writes everything out. Each step runs even if an earlier one failed.
    fn finish(mut self) -> Result<Summary> {
        let length = self.shared.clock().length();
        if let Err(err) = self.last_frame(length) {
            self.fail(err);
        }
        if let Err(err) = self.inputs.release_all(&self.shared) {
            self.fail(err);
        }
        if let Err(err) = self.pipeline.encoder.drain(&mut self.packets) {
            self.fail(err);
        }
        let written = self.muxer.write_video(&mut self.packets);
        // The audio thread reports its own failures.
        if let Some(audio) = self.audio.take() {
            let _ = audio.finish(length);
        }
        let closed = self.muxer.finish();
        let project = self.inputs.finish();
        self.pipeline.stats.report(self.pipeline.encoder.name());
        written?;
        closed?;
        Ok(Summary {
            path: self.output,
            project: project?,
            duration: length,
            frames: self.progress.frames,
            dropped: self.progress.dropped,
        })
    }
}

/// The size of the video and how much smaller than the captured area it is.
fn video_size(source: &Source, capture: &Capture) -> Result<(u32, u32, f32)> {
    let (width, height) = source
        .crop
        .map_or_else(|| capture.size(), |crop| (crop.w, crop.h));
    if width < MINIMUM_SIZE || height < MINIMUM_SIZE {
        return Err(RecordError::RegionTooSmall(MINIMUM_SIZE));
    }
    Ok(encodable(width, height))
}

/// Even numbers, as 4:2:0 video needs them, within what an encoder takes.
fn encodable(width: u32, height: u32) -> (u32, u32, f32) {
    let zoom = (MAXIMUM_SIZE as f32 / width.max(height) as f32).min(1.0);
    let scaled = |side: u32| ((side as f32 * zoom) as u32 & !1).max(MINIMUM_SIZE);
    (scaled(width), scaled(height), zoom)
}

fn mapping(source: &Source, pipeline: &Pipeline) -> Mapping {
    let crop = source.crop.map_or((0, 0), |c| (c.x, c.y));
    Mapping {
        origin: (source.origin.0 + crop.0, source.origin.1 + crop.1),
        placement: pipeline.compositor.placement().unwrap_or(Placement {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }),
    }
}

/// Creates the MP4 file and, if there is anything to hear, starts the audio thread.
fn open_output(
    request: &RecordingRequest,
    header: Header,
    shared: &Arc<Shared>,
    events: &Sender<RecorderEvent>,
) -> Result<(Muxer, Option<AudioThread>)> {
    let settings = &request.settings;
    let cursor = &settings.cursor;
    let mixer = Mixer::new(&settings.audio, cursor.click_sound, cursor.click_volume);
    // They only name the tracks.
    let devices = audio::list().unwrap_or_default();
    let tracks = mixer.track_configs(&settings.audio.devices, &devices);
    let video = VideoConfig {
        width: header.width,
        height: header.height,
        fps: header.fps,
    };
    let audible = !tracks.is_empty();
    let muxer = Muxer::create(&request.output, video, tracks)?;
    let thread = audible
        .then(|| {
            AudioThread::start(audio::Setup {
                devices: settings.audio.devices.clone(),
                mixer,
                muxer: muxer.clone(),
                shared: shared.clone(),
                events: events.clone(),
            })
        })
        .transpose()
        .inspect_err(|_| discard(&request.output))?;
    Ok((muxer, thread))
}

/// Removes the file of a recording that never started.
fn discard(output: &Path) {
    let _ = std::fs::remove_file(output);
}

#[cfg(test)]
mod tests {
    use super::encodable;

    #[test]
    fn large_screens_are_scaled_to_what_encoders_take() {
        assert_eq!(encodable(3839, 2160), (3838, 2160, 1.0));
        assert_eq!(encodable(5120, 1440), (4096, 1152, 0.8));
    }
}
