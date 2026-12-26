//! The recording state machine: Idle, CountingDown, Starting, Recording, Paused, Saving and, for
//! layer recordings, Exporting.
//!
//! The recorder is only called from worker threads or for calls that return at once. A generation
//! counter drops the result of a start that was cancelled. [`RecordingSession::tick`] advances the
//! countdown and collects what the workers and the recorder reported.

mod choice;
mod event;
mod files;
mod open;
mod phase;
mod worker;

#[cfg(test)]
mod tests;

pub use choice::RecordChoice;
pub use event::{PERMISSION_COVERS_CLICKS, RecordingEvent, error_message};
pub use files::name_preview;
pub use open::{OpenError, Opened};
pub use phase::RecordingState;
use phase::{Countdown, Live, Phase};

use crate::clock::{Clock, WallClock};
use crate::workflow::HIDE_SETTLE;
use ferroshot_core::settings::recording::RecordingSettings;
use ferroshot_core::settings::{MAX_DELAY_MS, Settings};
use ferroshot_record::{
    AudioDevice, Capabilities, ExportRequest, InputAccess, RecordError, RecorderBackend,
    RecorderEvent, Recording, RecordingRequest, Summary, Target,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread::JoinHandle;
use std::time::Duration;
use worker::{Finished, Worker};

pub struct RecordingSession {
    worker: Worker,
    inbox: Receiver<Finished>,
    clock: Arc<dyn Clock>,
    wall: Box<dyn WallClock>,
    settings: Settings,
    phase: Phase,
    generation: u64,
    stopping: Option<JoinHandle<()>>,
    capabilities: Option<Capabilities>,
    devices: Option<Arc<[AudioDevice]>>,
    last: Option<Summary>,
    dropped_reported: bool,
    /// Missing input was announced for the current recording, before or by its start.
    input_reported: bool,
    opening: usize,
    queued: Vec<RecordingEvent>,
}

impl RecordingSession {
    pub fn new(
        backend: Box<dyn RecorderBackend>,
        settings: Settings,
        wall: Box<dyn WallClock>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let (results, inbox) = channel();
        let worker = Worker {
            backend: Arc::from(backend),
            results,
        };
        Self {
            worker,
            inbox,
            clock,
            wall,
            settings,
            phase: Phase::Idle,
            generation: 0,
            stopping: None,
            capabilities: None,
            devices: None,
            last: None,
            dropped_reported: false,
            input_reported: false,
            opening: 0,
            queued: Vec::new(),
        }
    }

    pub fn state(&self) -> RecordingState {
        self.phase.state()
    }

    pub fn is_idle(&self) -> bool {
        matches!(self.phase, Phase::Idle)
    }

    pub fn settings(&self) -> &RecordingSettings {
        &self.settings.recording
    }

    /// A recording already running keeps the settings it started with.
    pub fn update_settings(&mut self, mut settings: Settings) {
        settings.validate();
        self.settings = settings;
    }

    /// Time left until the recording starts.
    pub fn remaining(&self) -> Option<Duration> {
        match &self.phase {
            Phase::CountingDown(countdown) => Some(countdown.remaining),
            _ => None,
        }
    }

    /// Whether the application window has to be out of the way now.
    pub fn wants_window_out_of_the_way(&self) -> bool {
        self.phase.wants_window_out_of_the_way()
    }

    /// Recorded time without the pauses.
    pub fn elapsed(&self) -> Duration {
        match &self.phase {
            Phase::Live(live) => live.elapsed(self.clock.now()),
            _ => Duration::ZERO,
        }
    }

    pub fn keys_visible(&self) -> bool {
        match &self.phase {
            Phase::Live(live) => live.keys_visible,
            _ => true,
        }
    }

    pub fn export_progress(&self) -> Option<f32> {
        match &self.phase {
            Phase::Exporting { progress, .. } => Some(*progress),
            _ => None,
        }
    }

    /// The recording saved last.
    pub fn last(&self) -> Option<&Summary> {
        self.last.as_ref()
    }

    /// `None` while they are still being probed.
    pub fn capabilities(&self) -> Option<Capabilities> {
        self.capabilities
    }

    pub fn refresh_capabilities(&self) {
        self.worker.capabilities();
    }

    /// `None` while the list is being read.
    pub fn devices(&self) -> Option<Arc<[AudioDevice]>> {
        self.devices.clone()
    }

    pub fn refresh_devices(&mut self) {
        self.devices = None;
        self.worker.devices();
    }

    /// Reads the project of an earlier recording; the result arrives with [`Self::tick`].
    pub fn open_project(&mut self, project: PathBuf) {
        self.opening += 1;
        self.worker.open(project);
    }

    pub fn is_opening(&self) -> bool {
        self.opening > 0
    }

    /// Counts down the capture delay, at least long enough for the window to get out of the way.
    pub fn start(&mut self, target: Target) {
        if !self.is_idle() {
            return;
        }
        self.report_missing_input();
        let delay = Duration::from_millis(u64::from(self.settings.delay_ms.min(MAX_DELAY_MS)));
        self.phase = Phase::CountingDown(Countdown {
            target,
            remaining: delay.max(HIDE_SETTLE),
            last_tick: self.clock.now(),
        });
    }

    /// Effects that would be silently missing are announced.
    fn report_missing_input(&mut self) {
        self.input_reported = false;
        let recording = &self.settings.recording;
        let Some(access) = self.capabilities.map(|caps| caps.input_events) else {
            return;
        };
        let clicks = (access != InputAccess::NeedsPermission || PERMISSION_COVERS_CLICKS)
            && (recording.cursor.click_animation || recording.cursor.click_sound);
        let wanted = recording.keys.show || clicks;
        let opted_in = access == InputAccess::NeedsOptIn && recording.wayland_input_access;
        if wanted && !opted_in && access != InputAccess::Available {
            self.on_input_missing(access);
        }
    }

    fn on_input_missing(&mut self, access: InputAccess) {
        if !std::mem::replace(&mut self.input_reported, true) {
            self.queued.push(RecordingEvent::InputMissing(access));
        }
    }

    /// Calls off a countdown or a start that has not returned yet.
    pub fn cancel(&mut self) -> bool {
        if !matches!(self.phase, Phase::CountingDown(_) | Phase::Starting(_)) {
            return false;
        }
        self.generation += 1;
        self.phase = Phase::Idle;
        self.queued.push(RecordingEvent::Cancelled);
        true
    }

    /// Finalizes the running recording, or calls off one that has not started.
    pub fn stop(&mut self) {
        match std::mem::take(&mut self.phase) {
            Phase::Live(live) => {
                self.stopping = Some(self.worker.stop(live.recording));
                self.phase = Phase::Saving(live.events);
            }
            other => {
                self.phase = other;
                self.cancel();
            }
        }
    }

    pub fn toggle_pause(&mut self) {
        let now = self.clock.now();
        if let Phase::Live(live) = &mut self.phase {
            live.toggle_pause(now);
        }
    }

    /// Hides or shows the key display of the running recording.
    pub fn toggle_keys(&mut self) {
        let shows_keys = self.settings.recording.keys.show;
        let Phase::Live(live) = &mut self.phase else {
            return;
        };
        if !shows_keys {
            return;
        }
        live.keys_visible = !live.keys_visible;
        live.recording.set_keys_visible(live.keys_visible);
        self.queued
            .push(RecordingEvent::KeysVisible(live.keys_visible));
    }

    /// Stops what is running. Returns whether nothing is left to wait for, so the application may end.
    pub fn shutdown(&mut self) -> bool {
        if matches!(self.phase, Phase::CountingDown(_) | Phase::Starting(_)) {
            self.cancel();
        }
        if matches!(self.phase, Phase::Live(_)) {
            self.stop();
        }
        self.is_idle()
    }

    /// Burns the events of the layer recording `video` into a new file, in the style of `style`.
    pub fn export(
        &mut self,
        video: PathBuf,
        project: PathBuf,
        style: RecordingSettings,
        delete_project: bool,
    ) {
        if !self.is_idle() {
            return;
        }
        let output = match files::export_path(&video, &self.wall.now()) {
            Ok(output) => output,
            Err(err) => return self.queued.push(RecordingEvent::ExportFailed(err.into())),
        };
        let (events, received) = channel();
        self.phase = Phase::Exporting {
            events: received,
            progress: 0.0,
            delete: delete_project.then(|| project.clone()),
        };
        let request = ExportRequest {
            video,
            project,
            output,
            settings: style,
        };
        self.worker.export(request, events);
    }

    /// Advances the countdown and collects results. Call it every frame.
    pub fn tick(&mut self) -> Vec<RecordingEvent> {
        self.advance_countdown();
        self.drain_recorder();
        while let Ok(finished) = self.inbox.try_recv() {
            self.receive(finished);
        }
        std::mem::take(&mut self.queued)
    }

    fn advance_countdown(&mut self) {
        let now = self.clock.now();
        let Phase::CountingDown(countdown) = &mut self.phase else {
            return;
        };
        let elapsed = now.saturating_sub(countdown.last_tick);
        countdown.last_tick = now;
        countdown.remaining = countdown.remaining.saturating_sub(elapsed);
        if countdown.remaining.is_zero() {
            let target = countdown.target;
            self.begin(target);
        }
    }

    fn begin(&mut self, target: Target) {
        let settings = self.settings.recording.clone();
        let output = match files::recording_path(&settings, &self.wall.now()) {
            Ok(output) => output,
            Err(err) => {
                self.phase = Phase::Idle;
                return self.queued.push(RecordingEvent::StartFailed(err.into()));
            }
        };
        let (events, received) = channel();
        self.generation += 1;
        self.dropped_reported = false;
        self.phase = Phase::Starting(received);
        let request = RecordingRequest {
            target,
            output,
            settings,
            include_pointer: true,
        };
        self.worker.start(self.generation, request, events);
    }

    /// Events sent while starting stay queued until the start has returned.
    fn drain_recorder(&mut self) {
        let received: Vec<RecorderEvent> = match &self.phase {
            Phase::Live(live) => live.events.try_iter().collect(),
            Phase::Saving(events) | Phase::Exporting { events, .. } => events.try_iter().collect(),
            _ => return,
        };
        for event in received {
            self.on_recorder_event(event);
        }
    }

    fn on_recorder_event(&mut self, event: RecorderEvent) {
        match event {
            RecorderEvent::Started => {}
            RecorderEvent::SoftwareEncoder => self.queued.push(RecordingEvent::SoftwareEncoder),
            RecorderEvent::DeviceLost(name) => {
                self.queued.push(RecordingEvent::DeviceLost(name));
            }
            RecorderEvent::InputMissing(access) => self.on_input_missing(access),
            RecorderEvent::PointerLost => self.queued.push(RecordingEvent::PointerLost),
            RecorderEvent::DroppedFrames(count) => self.on_dropped(count),
            RecorderEvent::ExportProgress(done) => self.on_progress(done),
            RecorderEvent::Failed(err) => self.on_failed(err),
        }
    }

    fn on_dropped(&mut self, count: u64) {
        if count == 0 || std::mem::replace(&mut self.dropped_reported, true) {
            return;
        }
        self.queued.push(RecordingEvent::DroppedFrames(count));
    }

    fn on_progress(&mut self, done: f32) {
        if let Phase::Exporting { progress, .. } = &mut self.phase {
            *progress = done.clamp(0.0, 1.0);
        }
    }

    fn on_failed(&mut self, err: RecordError) {
        self.queued.push(RecordingEvent::Failed(err));
        if matches!(self.phase, Phase::Live(_)) {
            self.stop();
        }
    }

    fn receive(&mut self, finished: Finished) {
        match finished {
            Finished::Started { generation, result } => self.on_started(generation, result),
            Finished::Stopped(result) => self.on_stopped(result),
            Finished::Exported(result) => self.on_exported(result),
            Finished::Devices(result) => self.on_devices(result),
            Finished::Capabilities(found) => self.capabilities = Some(found),
            Finished::Opened(result) => self.on_opened(result),
        }
    }

    fn on_started(
        &mut self,
        generation: u64,
        result: ferroshot_record::Result<Box<dyn Recording>>,
    ) {
        if generation != self.generation {
            if let Ok(recording) = result {
                self.stopping = Some(worker::discard(recording));
            }
            return;
        }
        let Phase::Starting(events) = std::mem::take(&mut self.phase) else {
            return;
        };
        match result {
            Ok(recording) => {
                self.phase = Phase::Live(Live {
                    recording,
                    events,
                    banked: Duration::ZERO,
                    running_since: Some(self.clock.now()),
                    keys_visible: true,
                });
                self.drain_recorder();
            }
            Err(err) => self.queued.push(RecordingEvent::StartFailed(err)),
        }
    }

    fn on_stopped(&mut self, result: ferroshot_record::Result<Summary>) {
        self.drain_recorder();
        self.phase = Phase::Idle;
        match result {
            Ok(summary) => {
                self.last = Some(summary.clone());
                self.queued.push(RecordingEvent::Saved(summary));
            }
            Err(err) => self.queued.push(RecordingEvent::StopFailed(err)),
        }
    }

    fn on_exported(&mut self, result: ferroshot_record::Result<PathBuf>) {
        self.drain_recorder();
        let Phase::Exporting { delete, .. } = std::mem::take(&mut self.phase) else {
            return;
        };
        let output = match result {
            Ok(output) => output,
            Err(err) => return self.queued.push(RecordingEvent::ExportFailed(err)),
        };
        self.queued.push(RecordingEvent::Exported(output));
        if let Some(project) = delete {
            self.delete_project(project);
        }
    }

    fn on_opened(&mut self, result: Result<Opened, OpenError>) {
        self.opening = self.opening.saturating_sub(1);
        self.queued.push(match result {
            Ok(opened) => RecordingEvent::ProjectOpened(opened),
            Err(err) => RecordingEvent::OpenFailed(err),
        });
    }

    fn delete_project(&mut self, project: PathBuf) {
        if let Err(err) = std::fs::remove_file(&project) {
            let why = err.to_string();
            self.queued.push(RecordingEvent::ProjectKept(project, why));
            return;
        }
        if let Some(last) = &mut self.last {
            last.project = last.project.take().filter(|kept| *kept != project);
        }
    }

    fn on_devices(&mut self, result: ferroshot_record::Result<Vec<AudioDevice>>) {
        match result {
            Ok(devices) => self.devices = Some(devices.into()),
            Err(err) => {
                self.devices = Some(Arc::new([]));
                self.queued.push(RecordingEvent::DevicesFailed(err));
            }
        }
    }
}

/// The last resort when the application ends while recording: the file still gets finalized.
impl Drop for RecordingSession {
    fn drop(&mut self) {
        if let Phase::Live(live) = std::mem::take(&mut self.phase)
            && let Err(err) = live.recording.stop()
        {
            log::warn!("cannot finalize the recording: {err}");
        }
        if let Some(handle) = self.stopping.take() {
            let _ = handle.join();
        }
    }
}
