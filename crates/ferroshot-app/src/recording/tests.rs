use super::*;
use crate::clock::{FixedWallClock, ManualClock};
use ferroshot_core::naming::DateTimeParts;
use ferroshot_core::settings::recording::EffectsMode;
use ferroshot_record::sys::mock::{MockCall, MockRecorder};
use ferroshot_record::{Permission, project};
use std::path::Path;
use std::time::Instant;

const NOW: DateTimeParts = DateTimeParts {
    year: 2026,
    month: 1,
    day: 2,
    hour: 3,
    minute: 4,
    second: 5,
};

struct Rig {
    session: RecordingSession,
    clock: ManualClock,
    backend: Arc<MockRecorder>,
    dir: tempfile::TempDir,
}

/// Lets the test read the calls after the session took the backend.
struct Shared(Arc<MockRecorder>);

impl RecorderBackend for Shared {
    fn capabilities(&self) -> Capabilities {
        self.0.capabilities()
    }

    fn audio_devices(&self) -> ferroshot_record::Result<Vec<AudioDevice>> {
        self.0.audio_devices()
    }

    fn start(
        &self,
        request: RecordingRequest,
        events: std::sync::mpsc::Sender<RecorderEvent>,
    ) -> ferroshot_record::Result<Box<dyn Recording>> {
        self.0.start(request, events)
    }

    fn export(
        &self,
        request: ExportRequest,
        events: std::sync::mpsc::Sender<RecorderEvent>,
    ) -> ferroshot_record::Result<()> {
        self.0.export(request, events)
    }
}

fn rig_with(recorder: MockRecorder, edit: impl FnOnce(&mut Settings)) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = Settings::default();
    settings.recording.save_dir = dir.path().to_path_buf();
    edit(&mut settings);
    let clock = ManualClock::default();
    let backend = Arc::new(recorder);
    let session = RecordingSession::new(
        Box::new(Shared(backend.clone())),
        settings,
        Box::new(FixedWallClock(NOW)),
        Arc::new(clock.clone()),
    );
    Rig {
        session,
        clock,
        backend,
        dir,
    }
}

fn rig() -> Rig {
    rig_with(MockRecorder::default(), |_| {})
}

impl Rig {
    /// Ticks until the state is reached and returns what was reported on the way.
    fn run_to(&mut self, state: RecordingState) -> Vec<RecordingEvent> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut events = Vec::new();
        while Instant::now() < deadline {
            events.extend(self.session.tick());
            if self.session.state() == state {
                return events;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!(
            "{state:?} was not reached, still {:?}",
            self.session.state()
        );
    }

    fn record(&mut self) -> Vec<RecordingEvent> {
        self.session.start(Target::Monitor(0));
        self.clock.advance_ms(HIDE_SETTLE.as_millis() as u64);
        self.run_to(RecordingState::Recording)
    }
}

#[test]
fn a_recording_counts_down_starts_pauses_and_saves() {
    let mut rig = rig();
    rig.session.start(Target::Monitor(0));
    assert_eq!(rig.session.state(), RecordingState::CountingDown);
    rig.clock.advance_ms(HIDE_SETTLE.as_millis() as u64);
    rig.run_to(RecordingState::Recording);
    rig.clock.advance_ms(2000);
    rig.session.toggle_pause();
    rig.clock.advance_ms(5000);
    assert_eq!(rig.session.state(), RecordingState::Paused);
    assert_eq!(rig.session.elapsed(), Duration::from_secs(2));
    rig.session.toggle_pause();
    rig.clock.advance_ms(1000);
    assert_eq!(rig.session.elapsed(), Duration::from_secs(3));
    rig.session.stop();
    let events = rig.run_to(RecordingState::Idle);
    let path = rig.dir.path().join("Recording_20260102_030405.mp4");
    assert!(matches!(&events[..], [RecordingEvent::Saved(s)] if s.path == path));
    assert_eq!(rig.session.last().map(|s| s.path.clone()), Some(path));
}

#[test]
fn the_capture_delay_is_counted_down_first() {
    let mut rig = rig_with(MockRecorder::default(), |s| s.delay_ms = 3000);
    rig.session.start(Target::ActiveWindow);
    assert!(!rig.session.wants_window_out_of_the_way());
    rig.clock.advance_ms(2000);
    rig.session.tick();
    assert_eq!(rig.session.remaining(), Some(Duration::from_secs(1)));
}

#[test]
fn a_cancelled_countdown_never_reaches_the_recorder() {
    let mut rig = rig();
    rig.session.start(Target::Monitor(0));
    assert!(rig.session.cancel());
    rig.clock.advance_ms(10_000);
    assert_eq!(rig.session.tick(), [RecordingEvent::Cancelled]);
    assert!(rig.backend.calls().is_empty());
}

#[test]
fn a_start_cancelled_late_is_stopped_and_leaves_no_file() {
    let mut rig = rig();
    rig.session.start(Target::Monitor(0));
    rig.clock.advance_ms(1000);
    // Not `tick`, which could already collect the result of the start.
    rig.session.advance_countdown();
    assert!(rig.session.cancel());
    let deadline = Instant::now() + Duration::from_secs(5);
    while !rig.backend.calls().contains(&MockCall::Stop) {
        assert!(Instant::now() < deadline);
        rig.session.tick();
        std::thread::sleep(Duration::from_millis(2));
    }
    let files = rig.dir.path().to_path_buf();
    drop(rig.session);
    assert_eq!(std::fs::read_dir(files).unwrap().count(), 0);
}

#[test]
fn a_failing_start_is_reported() {
    let denied = RecordError::PermissionDenied(Permission::Microphone);
    let recorder = MockRecorder::default().with_error(denied.clone());
    let mut rig = rig_with(recorder, |_| {});
    rig.session.start(Target::Monitor(0));
    rig.clock.advance_ms(1000);
    assert_eq!(
        rig.run_to(RecordingState::Idle),
        [RecordingEvent::StartFailed(denied)]
    );
}

#[test]
fn warnings_are_passed_on_and_dropped_frames_only_once() {
    let recorder = MockRecorder::default().with_events(vec![
        RecorderEvent::SoftwareEncoder,
        RecorderEvent::DeviceLost("mic".into()),
        RecorderEvent::DroppedFrames(1),
        RecorderEvent::DroppedFrames(2),
        RecorderEvent::InputMissing(InputAccess::NeedsOptIn),
        RecorderEvent::InputMissing(InputAccess::NeedsOptIn),
        RecorderEvent::PointerLost,
    ]);
    let mut rig = rig_with(recorder, |_| {});
    assert_eq!(
        rig.record(),
        [
            RecordingEvent::SoftwareEncoder,
            RecordingEvent::DeviceLost("mic".into()),
            RecordingEvent::DroppedFrames(1),
            RecordingEvent::InputMissing(InputAccess::NeedsOptIn),
            RecordingEvent::PointerLost,
        ]
    );
}

#[test]
fn a_broken_recording_is_finalized() {
    let broken = RecordError::Backend("gone".into());
    let recorder = MockRecorder::default().with_events(vec![RecorderEvent::Failed(broken.clone())]);
    let mut rig = rig_with(recorder, |_| {});
    rig.session.start(Target::Monitor(0));
    rig.clock.advance_ms(1000);
    let events = rig.run_to(RecordingState::Idle);
    assert_eq!(events[0], RecordingEvent::Failed(broken));
    assert!(matches!(events[1], RecordingEvent::Saved(_)));
}

#[test]
fn shutting_down_finalizes_before_the_application_may_end() {
    let mut rig = rig();
    rig.record();
    assert!(!rig.session.shutdown());
    assert_eq!(rig.session.state(), RecordingState::Saving);
    rig.run_to(RecordingState::Idle);
    assert!(rig.session.shutdown());
}

#[test]
fn dropping_the_session_stops_the_recording() {
    let mut rig = rig();
    rig.record();
    let path = rig.dir.path().join("Recording_20260102_030405.mp4");
    drop(rig.session);
    assert!(rig.backend.calls().contains(&MockCall::Stop));
    assert!(path.exists());
}

#[test]
fn keys_can_only_be_toggled_when_they_are_shown() {
    let mut off = rig();
    off.record();
    off.session.toggle_keys();
    assert!(off.session.keys_visible());
    let mut on = rig_with(MockRecorder::default(), |s| s.recording.keys.show = true);
    on.record();
    on.session.toggle_keys();
    assert!(!on.session.keys_visible());
    assert!(
        on.backend
            .calls()
            .contains(&MockCall::SetKeysVisible(false))
    );
}

#[test]
fn missing_input_access_is_announced_unless_opted_in() {
    let needs_opt_in = Capabilities {
        input_events: InputAccess::NeedsOptIn,
        ..Capabilities::default()
    };
    for (opted_in, expected) in [(false, 1), (true, 0)] {
        let recorder = MockRecorder::default().with_capabilities(needs_opt_in);
        let mut rig = rig_with(recorder, |s| s.recording.wayland_input_access = opted_in);
        rig.session.refresh_capabilities();
        let deadline = Instant::now() + Duration::from_secs(5);
        while rig.session.capabilities().is_none() {
            assert!(Instant::now() < deadline);
            rig.session.tick();
        }
        rig.session.start(Target::Monitor(0));
        assert_eq!(rig.session.tick().len(), expected);
    }
}

fn layered() -> (Rig, PathBuf, PathBuf) {
    let mut rig = rig_with(MockRecorder::default(), |s| {
        s.recording.effects_mode = EffectsMode::SeparateLayer;
    });
    rig.record();
    rig.session.stop();
    rig.run_to(RecordingState::Idle);
    let last = rig.session.last().unwrap().clone();
    (rig, last.path, last.project.unwrap())
}

fn export(rig: &mut Rig, video: &Path, project: &Path, delete: bool) -> Vec<RecordingEvent> {
    let style = rig.session.settings().clone();
    rig.session
        .export(video.to_path_buf(), project.to_path_buf(), style, delete);
    assert_eq!(rig.session.state(), RecordingState::Exporting);
    rig.run_to(RecordingState::Idle)
}

#[test]
fn the_project_is_deleted_only_when_asked() {
    let (mut rig, video, project) = layered();
    let events = export(&mut rig, &video, &project, false);
    assert!(matches!(&events[..], [RecordingEvent::Exported(out)] if out.exists()));
    assert!(project.exists());
    export(&mut rig, &video, &project, true);
    assert!(!project.exists());
    assert_eq!(rig.session.last().unwrap().project, None);
}

#[test]
fn audio_devices_are_listed_on_a_worker() {
    let mut rig = rig();
    rig.session.refresh_devices();
    assert!(rig.session.devices().is_none());
    let deadline = Instant::now() + Duration::from_secs(5);
    while rig.session.devices().is_none() {
        assert!(Instant::now() < deadline);
        rig.session.tick();
    }
    assert_eq!(rig.session.devices().unwrap().len(), 2);
}

#[test]
fn every_event_has_a_translated_notice() {
    let summary = Summary {
        path: "/a.mp4".into(),
        project: None,
        duration: Duration::ZERO,
        frames: 1,
        dropped: 2,
    };
    let err = RecordError::Unsupported("x".into());
    let events = [
        RecordingEvent::Saved(summary),
        RecordingEvent::Cancelled,
        RecordingEvent::StartFailed(err.clone()),
        RecordingEvent::StopFailed(RecordError::Io("x".into())),
        RecordingEvent::Failed(RecordError::Backend("x".into())),
        RecordingEvent::SoftwareEncoder,
        RecordingEvent::DeviceLost("x".into()),
        RecordingEvent::DroppedFrames(1),
        RecordingEvent::InputMissing(InputAccess::NeedsPermission),
        RecordingEvent::InputMissing(InputAccess::NeedsOptIn),
        RecordingEvent::InputMissing(InputAccess::Unavailable),
        RecordingEvent::KeysVisible(true),
        RecordingEvent::KeysVisible(false),
        RecordingEvent::Exported("/b.mp4".into()),
        RecordingEvent::ExportFailed(RecordError::NewerProject),
        RecordingEvent::PointerLost,
        RecordingEvent::ProjectKept("/p".into(), "x".into()),
        RecordingEvent::DevicesFailed(RecordError::DeviceLost("x".into())),
        RecordingEvent::OpenFailed(OpenError::NoVideo("/a.mp4".into())),
        RecordingEvent::OpenFailed(OpenError::TooNew),
        RecordingEvent::OpenFailed(OpenError::Unreadable(RecordError::Io("x".into()))),
    ];
    let errors = [
        RecordError::PermissionDenied(Permission::ScreenRecording),
        RecordError::PermissionDenied(Permission::Microphone),
        RecordError::PermissionDenied(Permission::ScreenShare),
        RecordError::MissingPlugin("x".into()),
        RecordError::NoEncoder,
        RecordError::RegionTooSmall(2),
        RecordError::RegionSpansMonitors,
        RecordError::RegionOffScreen,
        RecordError::NoActiveWindow,
        RecordError::ScreenChanged,
        RecordError::WindowClosed,
    ];
    let failures = errors.map(RecordingEvent::StartFailed);
    for event in events.into_iter().chain(failures) {
        let text = event.notice().unwrap().text;
        let untranslated = ["{", "record.error", "record.notice"];
        assert!(
            !untranslated.iter().any(|part| text.contains(part)),
            "{text}"
        );
    }
}

/// Writes a project file and, if wanted, its video, then opens the project.
fn open(rig: &mut Rig, header: &str, video: bool) -> RecordingEvent {
    let project = rig.dir.path().join("Earlier.ferroshot-project");
    std::fs::write(&project, header).unwrap();
    if video {
        std::fs::write(project.with_extension("mp4"), b"video").unwrap();
    }
    rig.session.open_project(project);
    assert!(rig.session.is_opening());
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < deadline);
        if let Some(event) = rig.session.tick().pop() {
            assert!(!rig.session.is_opening());
            return event;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn header(version: u32) -> String {
    format!("{{\"version\":{version},\"width\":640,\"height\":480,\"fps\":30,\"scale\":1.0}}\n")
}

#[test]
fn the_project_of_an_earlier_run_is_opened_with_its_video() {
    let mut rig = rig();
    let event = open(&mut rig, &header(project::VERSION), true);
    let project = rig.dir.path().join("Earlier.ferroshot-project");
    let video = project::path_for(&project.with_extension("mp4"));
    assert_eq!(video, project);
    let opened = Opened {
        video: project.with_extension("mp4"),
        project,
    };
    assert_eq!(event, RecordingEvent::ProjectOpened(opened));
}

#[test]
fn a_project_without_its_video_is_refused() {
    let mut rig = rig();
    let event = open(&mut rig, &header(project::VERSION), false);
    let video = rig.dir.path().join("Earlier.mp4");
    let error = OpenError::NoVideo(video);
    assert_eq!(event, RecordingEvent::OpenFailed(error));
}

#[test]
fn a_project_of_a_newer_version_is_told_apart() {
    let mut rig = rig();
    let event = open(&mut rig, &header(project::VERSION + 1), true);
    assert_eq!(event, RecordingEvent::OpenFailed(OpenError::TooNew));
}

#[test]
fn a_file_that_is_no_project_is_refused() {
    let mut rig = rig();
    let event = open(&mut rig, "not a project\n", true);
    assert!(matches!(
        event,
        RecordingEvent::OpenFailed(OpenError::Unreadable(_))
    ));
}

#[test]
fn a_missing_permission_is_reported_for_what_it_guards() {
    let caps = Capabilities {
        hardware_encoder: true,
        window_target: true,
        input_events: InputAccess::NeedsPermission,
    };
    let missing = RecordingEvent::InputMissing(InputAccess::NeedsPermission);
    for (keys, expected) in [(false, PERMISSION_COVERS_CLICKS), (true, true)] {
        let mut rig = rig_with(MockRecorder::default(), |s| {
            s.recording.keys.show = keys;
            s.recording.cursor.click_sound = true;
        });
        rig.session.receive(Finished::Capabilities(caps));
        rig.session.start(Target::Monitor(0));
        assert_eq!(rig.session.tick().contains(&missing), expected);
    }
}
