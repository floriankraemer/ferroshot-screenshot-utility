//! The state that the capture, input, audio and pipeline threads of one recording share. All of them
//! stamp with the same clock and go through the same [`Timeline`], so pauses vanish from all of them.

use super::keys::Forwarded;
use crate::effects::{Renderer, Sprite, unchanged, visible_key};
use crate::project::{self, Entry, Header, Writer};
use crate::{
    InputEvent, InputKind, Point, PointerImage, RecordError, RecorderEvent, RecordingSettings,
    Rect, Result, Timeline,
};
use ferroshot_core::settings::recording::EffectsMode;
use gstreamer as gst;
use gstreamer::prelude::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// The monotonic clock of the pipeline.
pub fn now() -> Duration {
    let time = gst::SystemClock::obtain().time();
    Duration::from_nanos(time.nseconds())
}

pub struct Setup {
    pub settings: RecordingSettings,
    pub include_pointer: bool,
    /// The capture does not contain the pointer, so the renderer has to draw it.
    pub draws_pointer: bool,
    pub output: PathBuf,
}

/// The video geometry, known once the first caps arrive.
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    /// Monitor scale factor.
    pub scale: f32,
    /// The video's top-left corner in the coordinates the input sources report.
    pub origin: Point,
}

struct Scene {
    size: (u32, u32),
    origin: Point,
    renderer: Renderer,
    writer: Option<Writer>,
}

impl Scene {
    fn frame_point(&self, at: Point) -> Point {
        Point {
            x: at.x - self.origin.x,
            y: at.y - self.origin.y,
        }
    }

    fn translate(&self, kind: InputKind) -> InputKind {
        match kind {
            InputKind::PointerMoved(at) => InputKind::PointerMoved(self.frame_point(at)),
            InputKind::Button {
                button,
                pressed,
                at,
            } => InputKind::Button {
                button,
                pressed,
                at: self.frame_point(at),
            },
            key => key,
        }
    }

    fn write(&mut self, entry: &Entry) -> Result<()> {
        self.writer.as_mut().map_or(Ok(()), |w| w.write(entry))
    }
}

#[derive(Default)]
struct State {
    timeline: Option<Timeline>,
    paused: bool,
    scene: Option<Scene>,
    /// Last pointer position and image, replayed into a scene configured after them.
    pointer: Option<Point>,
    image: Option<Arc<PointerImage>>,
    keys_hidden: bool,
    keys: Forwarded,
    /// Click times the audio thread has not mixed yet.
    clicks: Vec<Duration>,
    frames: u64,
    last: Duration,
    /// The sprites of the last frame.
    shown: Vec<Sprite>,
    failure: Option<RecordError>,
}

impl State {
    fn position(&self) -> Option<Duration> {
        if self.paused {
            return None;
        }
        self.timeline.as_ref()?.position(now())
    }
}

pub struct Shared {
    setup: Setup,
    state: Mutex<State>,
    events: Mutex<Sender<RecorderEvent>>,
    pub stopping: AtomicBool,
    dropped: AtomicU64,
}

/// What `stop` needs for the summary.
pub struct Totals {
    pub duration: Duration,
    pub frames: u64,
    pub dropped: u64,
    pub project: Option<PathBuf>,
}

impl Shared {
    pub fn new(setup: Setup, events: Sender<RecorderEvent>) -> Arc<Self> {
        Arc::new(Self {
            setup,
            state: Mutex::default(),
            events: Mutex::new(events),
            stopping: AtomicBool::new(false),
            dropped: AtomicU64::new(0),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn settings(&self) -> &RecordingSettings {
        &self.setup.settings
    }

    pub fn layered(&self) -> bool {
        self.setup.settings.effects_mode == EffectsMode::SeparateLayer
    }

    pub fn stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    pub fn send(&self, event: RecorderEvent) {
        let events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        // A closed receiver is allowed by the contract.
        let _ = events.send(event);
    }

    /// Reports the first fatal error.
    pub fn fail(&self, error: RecordError) {
        let mut state = self.state();
        if state.failure.is_some() {
            return;
        }
        state.failure = Some(error.clone());
        drop(state);
        self.send(RecorderEvent::Failed(error));
    }

    pub fn failure(&self) -> Option<RecordError> {
        self.state().failure.clone()
    }

    pub fn add_dropped(&self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }

    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Releases every forwarded key, for when the real releases may not arrive or be kept.
    pub fn release_keys(&self) {
        let releases = self.state().keys.release_all();
        for release in releases {
            self.deliver(release);
        }
    }

    pub fn pause(&self) {
        self.release_keys();
        let mut state = self.state();
        state.paused = true;
        if let Some(timeline) = &mut state.timeline {
            timeline.pause(now());
        }
    }

    pub fn resume(&self) {
        let mut state = self.state();
        state.paused = false;
        if let Some(timeline) = &mut state.timeline {
            timeline.resume(now());
        }
    }

    pub fn set_keys_visible(&self, visible: bool) {
        if !visible {
            self.release_keys();
        }
        let mut state = self.state();
        state.keys_hidden = !visible;
        if let Some(scene) = &mut state.scene {
            scene.renderer.set_keys_visible(visible);
        }
    }

    fn new_scene(&self, geometry: Geometry) -> Result<Scene> {
        let settings = &self.setup.settings;
        let frame = Rect::new(0, 0, geometry.width, geometry.height);
        let header = Header {
            version: project::VERSION,
            width: geometry.width,
            height: geometry.height,
            fps: settings.fps,
            scale: geometry.scale,
        };
        let writer = self
            .layered()
            .then(|| Writer::create(&project::path_for(&self.setup.output), &header))
            .transpose()?;
        Ok(Scene {
            size: (geometry.width, geometry.height),
            origin: geometry.origin,
            renderer: Renderer::new(settings.cursor, settings.keys, frame, geometry.scale),
            writer,
        })
    }

    pub fn configured(&self) -> bool {
        self.state().scene.is_some()
    }

    /// Whether frames of `geometry` still have the size of the video.
    pub fn fits(&self, geometry: Geometry) -> bool {
        let size = self.state().scene.as_ref().map(|scene| scene.size);
        size == Some((geometry.width, geometry.height))
    }

    pub fn configure(&self, geometry: Geometry) {
        if self.configured() {
            return;
        }
        let scene = match self.new_scene(geometry) {
            Ok(scene) => scene,
            Err(error) => return self.fail(error),
        };
        let mut state = self.state();
        state.scene = Some(scene);
        let image = state.image.clone();
        let pointer = state.pointer.take();
        drop(state);
        self.pointer_image(image);
        if let Some(at) = pointer {
            self.input(InputKind::PointerMoved(at));
        }
    }

    /// Stamps the frame captured at `stamp` of [`now`]: its position in the video and, when effects are burned
    /// in, their sprites. `None` drops it (paused, or the video has no geometry yet).
    pub fn frame(&self, stamp: Duration) -> Option<(Duration, Vec<Sprite>)> {
        let mut state = self.state();
        if state.paused || state.scene.is_none() {
            return None;
        }
        let at = state
            .timeline
            .get_or_insert_with(|| Timeline::new(stamp))
            .position(stamp)?;
        state.frames += 1;
        state.last = at;
        let burn = !self.layered();
        let scene = state.scene.as_mut()?;
        let sprites = if burn {
            scene.renderer.sprites(at)
        } else {
            Vec::new()
        };
        state.shown.clone_from(&sprites);
        Some((at, sprites))
    }

    /// Whether a frame with the same picture as the last one would look the same.
    pub fn still(&self) -> bool {
        let mut state = self.state();
        let Some(at) = state.position() else {
            return false;
        };
        if self.layered() {
            return true;
        }
        let State { scene, shown, .. } = &mut *state;
        scene
            .as_mut()
            .is_some_and(|scene| unchanged(&scene.renderer.sprites(at), shown))
    }

    pub fn paused(&self) -> bool {
        self.state().paused
    }

    /// The current recording time; `None` before the first frame and while paused.
    pub fn position(&self) -> Option<Duration> {
        self.state().position()
    }

    /// Recording time of something that happened `ago`.
    pub fn position_ago(&self, ago: Duration) -> Option<Duration> {
        let state = self.state();
        if state.paused {
            return None;
        }
        state.timeline.as_ref()?.position(now().saturating_sub(ago))
    }

    /// Positions are in the input source's coordinates. A key press is kept only when the key
    /// display is on, not hidden, the recording runs and the filter allows the key.
    pub fn input(&self, kind: InputKind) {
        let keys = self.setup.settings.keys;
        let mut state = self.state();
        if let InputKind::PointerMoved(at) = kind {
            state.pointer = Some(at);
        }
        let shown = keys.show && !state.keys_hidden && state.position().is_some();
        let allowed = |key: &InputKind| shown && visible_key(keys.filter, key);
        let Some(kind) = state.keys.pass(allowed, kind) else {
            return;
        };
        drop(state);
        self.deliver(kind);
    }

    fn deliver(&self, kind: InputKind) {
        let mut state = self.state();
        // Before the first frame nothing has a time yet; the pointer is replayed by `configure`.
        let at = match state.position() {
            Some(at) => at,
            None if state.timeline.is_none() && matches!(kind, InputKind::PointerMoved(_)) => {
                Duration::ZERO
            }
            None => return,
        };
        if matches!(kind, InputKind::Button { pressed: true, .. }) {
            state.clicks.push(at);
        }
        let layered = self.layered();
        let Some(scene) = &mut state.scene else {
            return;
        };
        let event = InputEvent {
            at,
            kind: scene.translate(kind),
        };
        scene.renderer.handle(&event);
        let written = if layered {
            scene.write(&Entry::Input(event))
        } else {
            Ok(())
        };
        drop(state);
        if let Err(error) = written {
            self.fail(error);
        }
    }

    pub fn pointer_image(&self, image: Option<Arc<PointerImage>>) {
        let mut state = self.state();
        state.image.clone_from(&image);
        if !self.setup.include_pointer {
            return;
        }
        let at = state.position().unwrap_or_default();
        let layered = self.layered();
        let draws = self.setup.draws_pointer;
        let Some(scene) = &mut state.scene else {
            return;
        };
        let written = if layered {
            scene.write(&Entry::Pointer { at, image })
        } else {
            if draws {
                scene.renderer.set_pointer_image(image);
            }
            Ok(())
        };
        drop(state);
        if let Err(error) = written {
            self.fail(error);
        }
    }

    /// The last pointer position the input sources reported.
    pub fn pointer(&self) -> Point {
        self.state().pointer.unwrap_or_default()
    }

    pub fn take_clicks(&self) -> Vec<Duration> {
        std::mem::take(&mut self.state().clicks)
    }

    /// Where the recording ends if it stops now.
    pub fn end(&self) -> Duration {
        let state = self.state();
        state.position().unwrap_or_default().max(state.last)
    }

    /// Closes the project file.
    pub fn finish(&self) -> Result<Totals> {
        self.release_keys();
        let mut state = self.state();
        let writer = state.scene.as_mut().and_then(|scene| scene.writer.take());
        let project = writer
            .is_some()
            .then(|| project::path_for(&self.setup.output));
        let frame = Duration::from_secs(1) / self.setup.settings.fps.max(1);
        let totals = Totals {
            duration: state.last + frame,
            frames: state.frames,
            dropped: self.dropped(),
            project,
        };
        drop(state);
        writer.map_or(Ok(()), Writer::finish)?;
        Ok(totals)
    }
}
