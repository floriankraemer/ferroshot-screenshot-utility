use super::*;
use crate::action::{Action, RecordAction};
use ferroshot_app::clock::{FixedWallClock, SystemClock};
use ferroshot_app::output::{Launcher, Output, OutputError};
use ferroshot_app::session::Session;
use ferroshot_app::{ClipboardError, ClipboardSink};
use ferroshot_core::capture::sys::mock::MockBackend;
use ferroshot_core::naming::DateTimeParts;
use ferroshot_core::settings::{AfterCapture, Settings};
use ferroshot_record::Target;
use ferroshot_record::sys::mock::{MockCall, MockRecorder};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct Nothing;

impl ClipboardSink for Nothing {
    fn set_image(&self, _: &image::RgbaImage) -> Result<(), ClipboardError> {
        Ok(())
    }

    fn set_text(&self, _: &str) -> Result<(), ClipboardError> {
        Ok(())
    }
}

impl Launcher for Nothing {
    fn open_folder(&self, _: &Path) -> Result<(), OutputError> {
        Ok(())
    }

    fn open_with(&self, _: &Path, _: &str) -> Result<(), OutputError> {
        Ok(())
    }
}

struct Rig {
    ctx: Context,
    app: App,
    recorder: MockRecorder,
    frame: eframe::Frame,
    dir: tempfile::TempDir,
}

fn rig(after: AfterCapture, start_hidden: bool) -> Rig {
    rig_with(Box::new(Nothing), after, start_hidden)
}

fn rig_with(clipboard: Box<dyn ClipboardSink>, after: AfterCapture, start_hidden: bool) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = Settings {
        save_dir: dir.path().join("shots"),
        after_capture: after,
        ..Settings::default()
    };
    settings.recording.save_dir = dir.path().join("videos");
    let output = Output::new(
        clipboard,
        Box::new(Nothing),
        Box::new(FixedWallClock(DateTimeParts {
            year: 2026,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            second: 5,
        })),
    );
    let session = Session::new(Box::new(MockBackend::single()), settings.clone());
    let flow = Workflow::new(session, output, Arc::new(SystemClock::default()));
    let ctx = Context::default();
    let config = Config {
        settings_path: Some(dir.path().join("settings.toml")),
        start_hidden,
    };
    let recorder = MockRecorder::default();
    let recording = RecordingSession::new(
        Box::new(recorder.clone()),
        settings,
        Box::new(FixedWallClock(DateTimeParts {
            year: 2026,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            second: 5,
        })),
        Arc::new(SystemClock::default()),
    );
    let app = App::new(&ctx, flow, recording, Shell::detached(&ctx), config);
    Rig {
        ctx,
        app,
        recorder,
        frame: eframe::Frame::_new_kittest(),
        dir,
    }
}

impl Rig {
    fn logic(&mut self) {
        eframe::App::logic(&mut self.app, &self.ctx, &mut self.frame);
    }

    fn run_until_idle(&mut self) {
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while Instant::now() < deadline {
            self.logic();
            if self.app.flow.progress() == Progress::Idle {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the capture did not finish");
    }

    fn recorded_target(&self) -> Option<Target> {
        self.recorder.calls().iter().find_map(|call| match call {
            MockCall::Start(request) => Some(request.target),
            _ => None,
        })
    }

    fn act(&mut self, action: Action) {
        self.app.execute(&self.ctx, action);
    }
}

#[test]
fn a_screenshot_hides_the_window_then_opens_the_editor_in_it() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    rig.act(Action::TakeScreenshot);
    rig.logic();
    assert!(!rig.app.window.is_visible());
    rig.run_until_idle();
    assert!(rig.app.window.is_visible());
    assert!(rig.app.flow.editor().is_some());
}

#[test]
fn a_capture_started_while_hidden_shows_the_window_only_for_the_editor() {
    let mut rig = rig(AfterCapture::OpenEditor, true);
    rig.act(Action::Capture(
        ferroshot_core::capture::CaptureMode::FullScreen,
    ));
    rig.run_until_idle();
    assert!(rig.app.window.is_visible());
}

#[test]
fn a_hidden_capture_that_only_saves_leaves_nothing_to_show_and_quits() {
    let mut rig = rig(AfterCapture::Save, true);
    rig.act(Action::TakeScreenshot);
    rig.run_until_idle();
    assert!(!rig.app.window.is_visible());
    assert!(rig.app.window.is_quitting());
    assert_eq!(
        std::fs::read_dir(rig.dir.path().join("shots"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn save_writes_the_file_and_unlocks_the_file_actions() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    rig.act(Action::TakeScreenshot);
    rig.run_until_idle();
    assert!(rig.app.flow.saved_path().is_none());
    rig.act(Action::Save);
    let saved = rig.app.flow.saved_path().unwrap().to_path_buf();
    assert!(saved.exists());
    rig.act(Action::CopyPath);
    rig.act(Action::OpenFolder);
}

#[test]
fn escape_cancels_a_pending_capture_and_then_discards_the_capture() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    rig.act(Action::TakeScreenshot);
    rig.act(Action::Cancel);
    assert_eq!(rig.app.flow.progress(), Progress::Idle);
    assert!(rig.app.flow.editor().is_none());
    rig.act(Action::TakeScreenshot);
    rig.run_until_idle();
    rig.act(Action::Cancel);
    assert!(rig.app.flow.editor().is_none());
}

#[test]
fn applied_settings_reach_the_workflow_and_the_file() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    rig.act(Action::OpenSettings);
    let mut changed = rig.app.flow.settings().clone();
    changed.quality = 42;
    changed.keymap.insert("save".into(), "ctrl+alt+s".into());
    rig.app.views.settings = Some(SettingsView::new(changed, false));
    rig.act(Action::ApplySettings);
    assert_eq!(rig.app.flow.settings().quality, 42);
    let stored = Settings::load_from(&rig.dir.path().join("settings.toml"));
    assert_eq!(stored.quality, 42);
    rig.act(Action::CloseSettings);
    assert!(rig.app.views.settings.is_none());
}

#[test]
fn the_mode_and_options_picked_in_the_window_are_remembered() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    rig.act(Action::SetMode(ModeChoice::ActiveWindow));
    let options = Options {
        pointer: true,
        ..Options::of(rig.app.flow.settings())
    };
    rig.act(Action::SetOptions(options));
    let stored = Settings::load_from(&rig.dir.path().join("settings.toml"));
    assert_eq!(
        stored.default_mode,
        ferroshot_core::capture::CaptureMode::ActiveWindow
    );
    assert!(stored.include_pointer);
}

#[test]
fn a_second_launch_with_a_capture_flag_starts_that_capture() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    let args = |list: &[&str]| list.iter().map(|a| (*a).to_owned()).collect();
    rig.app
        .on_shell_event(&rig.ctx, shell::Event::Activate(args(&["--fullscreen"])));
    assert_ne!(rig.app.flow.progress(), Progress::Idle);
    rig.run_until_idle();
    assert!(rig.app.flow.editor().is_some());
}

#[test]
fn a_second_launch_without_flags_only_shows_the_window() {
    let mut rig = rig(AfterCapture::OpenEditor, true);
    rig.app
        .on_shell_event(&rig.ctx, shell::Event::Activate(Vec::new()));
    assert_eq!(rig.app.flow.progress(), Progress::Idle);
    assert!(rig.app.window.wants_to_be_shown());
}

#[derive(Clone, Default)]
struct CopiedImages(Arc<AtomicUsize>);

impl ClipboardSink for CopiedImages {
    fn set_image(&self, _: &image::RgbaImage) -> Result<(), ClipboardError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    fn set_text(&self, _: &str) -> Result<(), ClipboardError> {
        Ok(())
    }
}

fn images_copied_by(event: egui::Event) -> usize {
    let copied = CopiedImages::default();
    let mut rig = rig_with(Box::new(copied.clone()), AfterCapture::OpenEditor, false);
    rig.act(Action::TakeScreenshot);
    rig.run_until_idle();
    let input = egui::RawInput {
        events: vec![event],
        ..Default::default()
    };
    let Rig {
        ctx, app, frame, ..
    } = &mut rig;
    let mut output = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, frame));
    output.textures_delta.clear();
    copied.0.load(Ordering::Relaxed)
}

/// The window backend delivers the platform's copy keys as `Event::Copy`, never as key presses.
#[test]
fn the_platform_copy_keys_copy_the_screenshot() {
    assert_eq!(images_copied_by(egui::Event::Copy), 1);
}

#[test]
fn ctrl_insert_copies_the_screenshot() {
    let event = egui::Event::Key {
        key: egui::Key::Insert,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    assert_eq!(images_copied_by(event), 1);
}

#[test]
fn undo_and_tool_actions_reach_the_editor() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    rig.act(Action::TakeScreenshot);
    rig.run_until_idle();
    rig.act(Action::SelectTool(ferroshot_app::editor::Tool::Pen));
    assert_eq!(
        rig.app.flow.editor().unwrap().tool(),
        ferroshot_app::editor::Tool::Pen
    );
    rig.act(Action::Undo);
    rig.act(Action::Redo);
}

fn run_until_recording_is(rig: &mut Rig, state: RecordingState) {
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    while Instant::now() < deadline {
        rig.logic();
        if rig.app.recording.state() == state {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("{state:?} was not reached");
}

#[test]
fn recording_takes_the_window_out_of_the_way_until_it_is_saved() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    rig.act(Action::Record(RecordAction::Toggle));
    run_until_recording_is(&mut rig, RecordingState::Recording);
    assert!(!rig.app.window.is_visible());
    rig.act(Action::Record(RecordAction::Toggle));
    run_until_recording_is(&mut rig, RecordingState::Idle);
    assert!(rig.app.window.is_visible());
    assert!(rig.app.recording.last().unwrap().path.exists());
}

#[test]
fn quitting_while_recording_saves_first() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    rig.act(Action::Record(RecordAction::Toggle));
    run_until_recording_is(&mut rig, RecordingState::Recording);
    rig.act(Action::Quit);
    assert!(!rig.app.window.is_quitting());
    run_until_recording_is(&mut rig, RecordingState::Idle);
    assert!(rig.app.window.is_quitting());
    assert!(rig.app.recording.last().unwrap().path.exists());
}

#[test]
fn a_region_recording_starts_after_the_region_is_selected() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    rig.act(Action::SetMode(ModeChoice::Region));
    rig.act(Action::Record(RecordAction::Toggle));
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    while rig.app.flow.progress() != Progress::Selecting {
        assert!(Instant::now() < deadline);
        rig.logic();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let region = ferroshot_core::geometry::Rect::new(10, 10, 100, 50);
    rig.act(Action::ConfirmRegion(region));
    run_until_recording_is(&mut rig, RecordingState::Recording);
    assert!(rig.app.flow.editor().is_none());
    assert_eq!(rig.recorded_target(), Some(Target::Region(region)));
}

#[test]
fn a_recording_covers_what_the_capture_mode_says() {
    for (mode, target) in [
        (ModeChoice::FullScreen, Target::CurrentMonitor),
        (ModeChoice::CurrentMonitor, Target::CurrentMonitor),
        (ModeChoice::ActiveWindow, Target::ActiveWindow),
        (ModeChoice::WindowUnderCursor, Target::WindowUnderCursor),
    ] {
        let mut rig = rig(AfterCapture::OpenEditor, false);
        rig.act(Action::SetMode(mode));
        rig.act(Action::Record(RecordAction::Toggle));
        run_until_recording_is(&mut rig, RecordingState::Recording);
        assert_eq!(rig.recorded_target(), Some(target));
    }
}

/// Opens a project of an earlier run and waits for the answer of the worker.
fn open_project(rig: &mut Rig, video: bool) {
    let folder = rig.dir.path().join("videos");
    std::fs::create_dir_all(&folder).unwrap();
    let project = folder.join("Earlier.ferroshot-project");
    let header = r#"{"version":1,"width":640,"height":480,"fps":30,"scale":1.0}"#;
    std::fs::write(&project, format!("{header}\n")).unwrap();
    if video {
        std::fs::write(project.with_extension("mp4"), b"video").unwrap();
    }
    rig.app.recording.open_project(project);
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    while rig.app.recording.is_opening() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(5));
        rig.logic();
    }
}

#[test]
fn an_opened_project_is_offered_for_export() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    open_project(&mut rig, true);
    let view = rig.app.views.export.as_ref().unwrap();
    assert!(view.video.ends_with("Earlier.mp4"));
    assert!(!view.delete_project);
}

#[test]
fn a_project_without_video_opens_no_dialog() {
    let mut rig = rig(AfterCapture::OpenEditor, false);
    open_project(&mut rig, false);
    assert!(rig.app.views.export.is_none());
}
