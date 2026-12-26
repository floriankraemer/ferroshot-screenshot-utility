//! Sets a recording up and controls it.

use super::audio_out::AudioOut;
use super::devices::{self, SYSTEM_ID};
use super::inputs::{Area, Inputs, Log};
use super::mic::Mic;
use super::objc::SendRef;
use super::overlay::Painter;
use super::pacer::Pacer;
use super::presses::Presses;
use super::screen::{self, Screen};
use super::shared::Shared;
use super::tap::{Raw, RawKind, Tap};
use super::target::{self, Source};
use super::writer::{AudioFeed, VideoSpec, Writer};
use super::{clock, hardware, permissions};
use crate::audio::Mixer;
use crate::effects::Renderer;
use crate::project::{self, Header};
use crate::{InputAccess, RecorderEvent, Recording, RecordingRequest, Rect, Result, Summary};
use ferroshot_core::settings::recording::{EffectsMode, RecordingSettings};
use objc2_core_graphics::CGEvent;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Index and id of a microphone of the settings that is not connected or does not start.
type Missing = (usize, String);

struct Running {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Result<Summary>>>,
}

pub fn start(
    request: RecordingRequest,
    events: Sender<RecorderEvent>,
) -> Result<Box<dyn Recording>> {
    require_permissions(&request.settings)?;
    let source = target::resolve(request.target)?;
    let audio = &request.settings.audio;
    let cursor = &request.settings.cursor;
    let mixer = Mixer::new(audio, cursor.click_sound, cursor.click_volume);
    let shared = Arc::new(Shared::new(mixer, events));
    let pacer = prepare(&request, &source, shared.clone())?;
    let pacer = SendRef(pacer);
    let thread = thread::spawn(move || pacer.into_inner().run());
    Ok(Box::new(Running {
        shared,
        thread: Some(thread),
    }))
}

fn require_permissions(settings: &RecordingSettings) -> Result<()> {
    permissions::require_screen_recording()?;
    if settings.audio.devices.iter().any(|d| d.id != SYSTEM_ID) {
        permissions::require_microphone()?;
    }
    Ok(())
}

/// Creates the files and starts every source. A failure removes the empty files again.
fn prepare(request: &RecordingRequest, source: &Source, shared: Arc<Shared>) -> Result<Pacer> {
    let prepared = assemble(request, source, shared);
    if prepared.is_err() {
        // Nothing has been recorded yet, and the first error is the one to report.
        let _ = std::fs::remove_file(&request.output);
        let _ = std::fs::remove_file(project::path_for(&request.output));
    }
    prepared
}

fn assemble(request: &RecordingRequest, source: &Source, shared: Arc<Shared>) -> Result<Pacer> {
    let settings = &request.settings;
    let layered = settings.effects_mode == EffectsMode::SeparateLayer;
    let spec = VideoSpec {
        width: source.width,
        height: source.height,
        fps: settings.fps,
        hardware: hardware::available(source.width, source.height),
    };
    let tracks = shared.mixer().tracks().len();
    let feeds: Vec<_> = (0..tracks).map(|_| AudioFeed::Encode).collect();
    let writer = Writer::create(&request.output, &spec, &feeds, true)?;
    let (sender, events) = mpsc::channel();
    let (tap, access) = input_tap(settings, &sender);
    let log = layered.then(|| project_log(request, source)).transpose()?;
    let system_audio = settings
        .audio
        .devices
        .iter()
        .position(|d| d.id == SYSTEM_ID);
    let (mics, missing) = microphones(settings, &shared);
    let options = screen::Options {
        fps: settings.fps,
        show_cursor: request.include_pointer && !layered,
        system_audio,
    };
    let screen = Screen::start(source, &options, shared.clone())?;
    shared.start_clock();
    announce(&shared, spec.hardware, missing);
    if access != InputAccess::Available {
        shared.send(RecorderEvent::InputMissing(access));
    }
    place_pointer(&sender);
    let renderer = (!layered).then(|| {
        Renderer::new(
            settings.cursor,
            settings.keys,
            Rect::new(0, 0, source.width, source.height),
            source.scale as f32,
        )
    });
    Ok(Pacer {
        shared,
        screen,
        mics,
        inputs: Inputs {
            events,
            tap,
            area: Area {
                origin: source.origin,
                scale: source.scale,
                window: source.window,
            },
            filter: settings.keys.filter,
            log,
            presses: Presses::default(),
            seen: Duration::ZERO,
        },
        writer,
        painter: Painter::new(renderer),
        audio: AudioOut::new(tracks),
        interval: Duration::from_secs(1) / settings.fps.max(1),
        output: request.output.clone(),
        project: layered.then(|| project::path_for(&request.output)),
    })
}

/// A recording without clicks or keys is better than none, so nothing here is fatal.
fn input_tap(settings: &RecordingSettings, sender: &Sender<Raw>) -> (Option<Tap>, InputAccess) {
    if !needs_input(settings) {
        return (None, InputAccess::Available);
    }
    let keys = settings.keys.show && permissions::request_input_monitoring();
    let Ok(tap) = Tap::start(keys, sender.clone()) else {
        return (None, InputAccess::Unavailable);
    };
    let access = if settings.keys.show && !keys {
        InputAccess::NeedsPermission
    } else {
        InputAccess::Available
    };
    (Some(tap), access)
}

/// Layer mode always needs the pointer; burned-in effects only when one of them is on.
fn needs_input(settings: &RecordingSettings) -> bool {
    let cursor = &settings.cursor;
    settings.effects_mode == EffectsMode::SeparateLayer
        || cursor.highlight
        || cursor.click_animation
        || cursor.click_sound
        || settings.keys.show
}

fn project_log(request: &RecordingRequest, source: &Source) -> Result<Log> {
    let header = Header {
        version: project::VERSION,
        width: source.width,
        height: source.height,
        fps: request.settings.fps,
        scale: source.scale as f32,
    };
    Ok(Log {
        writer: project::Writer::create(&project::path_for(&request.output), &header)?,
        pointer: request.include_pointer,
        shape: None,
    })
}

/// The microphones of the settings that work, and those that do not.
fn microphones(settings: &RecordingSettings, shared: &Arc<Shared>) -> (Vec<Mic>, Vec<Missing>) {
    let mut mics = Vec::new();
    let mut missing = Vec::new();
    let wanted = settings.audio.devices.iter().enumerate();
    for (index, wanted) in wanted.filter(|(_, d)| d.id != SYSTEM_ID) {
        let device = devices::by_id(&wanted.id);
        match device.map(|device| Mic::start(device, index, shared.clone())) {
            Some(Ok(mic)) => mics.push(mic),
            _ => missing.push((index, wanted.id.clone())),
        }
    }
    (mics, missing)
}

fn announce(shared: &Shared, hardware: bool, missing: Vec<Missing>) {
    shared.send(RecorderEvent::Started);
    if !hardware {
        shared.send(RecorderEvent::SoftwareEncoder);
    }
    for (index, id) in missing {
        shared.mixer().device_lost(index);
        shared.send(RecorderEvent::DeviceLost(id));
    }
}

/// The effects need the pointer position before the mouse first moves.
fn place_pointer(sender: &Sender<Raw>) {
    if let Some(event) = CGEvent::new(None) {
        let _ = sender.send(Raw {
            stamp: clock::now(),
            kind: RawKind::Moved(CGEvent::location(Some(&event))),
        });
    }
}

impl Recording for Running {
    fn pause(&mut self) {
        self.shared.timeline().pause(clock::now());
        self.shared.release_due.store(true, Ordering::Relaxed);
    }

    fn resume(&mut self) {
        self.shared.timeline().resume(clock::now());
    }

    fn set_keys_visible(&mut self, visible: bool) {
        self.shared.keys_visible.store(visible, Ordering::Relaxed);
        if !visible {
            self.shared.release_due.store(true, Ordering::Relaxed);
        }
    }

    fn stop(mut self: Box<Self>) -> Result<Summary> {
        self.finish()
            .unwrap_or_else(|| Err(super::objc::backend("the recording thread is gone")))
    }
}

impl Running {
    fn finish(&mut self) -> Option<Result<Summary>> {
        self.shared.stopping.store(true, Ordering::Relaxed);
        self.thread.take()?.join().ok()
    }
}

/// Dropping a recording still finalises the file.
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
