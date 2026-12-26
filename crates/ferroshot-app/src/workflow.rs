//! The path from a capture request to its result: hide the window, count down, snapshot, select a region,
//! run the after-capture action, then edit, save and copy. The GUI shows what this reports and forwards input to it.

use crate::clock::Clock;
use crate::editor::Editor;
use crate::i18n::tr;
use crate::mode::{ModeChoice, is_interactive};
use crate::output::{Outcome, Output, OutputError, Source};
use crate::region::RegionSelector;
use crate::session::{CaptureRequest, Session, SessionEvent};
use ferroshot_core::annotate::Document;
use ferroshot_core::capture::{Capture, CaptureMode, CaptureOptions};
use ferroshot_core::geometry::{Monitor, Point, Rect};
use ferroshot_core::settings::Settings;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Time between hiding the application window and the capture, so the window is gone from the screenshot.
pub const HIDE_SETTLE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Error,
}

/// Something to tell the user. `folder` is what opens when the notice is clicked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub level: Level,
    pub text: String,
    pub folder: Option<PathBuf>,
}

impl Notice {
    pub fn info(text: String) -> Self {
        Self {
            level: Level::Info,
            text,
            folder: None,
        }
    }

    pub fn error(text: String) -> Self {
        Self {
            level: Level::Error,
            text,
            folder: None,
        }
    }
}

enum Phase {
    Idle,
    WaitingForClick(CaptureRequest),
    Settling {
        request: CaptureRequest,
        since: Duration,
    },
    Running {
        interactive: bool,
    },
    Selecting(RegionSelector),
}

/// What the user waits for. Everything but `Idle` needs the application window out of the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Idle,
    WaitingForClick,
    Settling,
    CountingDown { remaining_ms: u64 },
    Capturing,
    Selecting,
}

pub struct Workflow {
    session: Session,
    output: Output,
    clock: Arc<dyn Clock>,
    phase: Phase,
    mode: CaptureMode,
    editor: Option<Editor>,
    saved: Option<PathBuf>,
    editor_opened: bool,
    quit: bool,
    /// The running selection only asks for an area; nothing is captured from it.
    picking: bool,
    picked: Option<Rect>,
}

impl Workflow {
    pub fn new(session: Session, output: Output, clock: Arc<dyn Clock>) -> Self {
        let mode = session.settings().default_mode;
        Self {
            session,
            output,
            clock,
            phase: Phase::Idle,
            mode,
            editor: None,
            saved: None,
            editor_opened: false,
            quit: false,
            picking: false,
            picked: None,
        }
    }

    pub fn settings(&self) -> &Settings {
        self.session.settings()
    }

    /// A changed default mode becomes the mode of the next capture.
    pub fn update_settings(&mut self, settings: Settings) {
        if settings.default_mode != self.settings().default_mode {
            self.mode = settings.default_mode;
        }
        self.session.update_settings(settings);
    }

    pub fn mode(&self) -> CaptureMode {
        self.mode
    }

    /// Picks the mode for the next capture. Returns whether the settings changed and need saving.
    pub fn set_mode(&mut self, mode: CaptureMode) -> bool {
        self.mode = mode;
        let mut settings = self.settings().clone();
        if !settings.remember_mode || settings.default_mode == mode {
            return false;
        }
        settings.default_mode = mode;
        self.update_settings(settings);
        true
    }

    pub fn progress(&self) -> Progress {
        match &self.phase {
            Phase::Idle => Progress::Idle,
            Phase::WaitingForClick(_) => Progress::WaitingForClick,
            Phase::Settling { .. } => Progress::Settling,
            Phase::Selecting(_) => Progress::Selecting,
            Phase::Running { .. } => match self.session.remaining_ms() {
                Some(remaining_ms) => Progress::CountingDown { remaining_ms },
                None => Progress::Capturing,
            },
        }
    }

    pub fn editor(&self) -> Option<&Editor> {
        self.editor.as_ref()
    }

    pub fn editor_mut(&mut self) -> Option<&mut Editor> {
        self.editor.as_mut()
    }

    /// The region selector and the desktop snapshot it selects from.
    pub fn selection(&mut self) -> Option<(&mut RegionSelector, &Capture)> {
        let Phase::Selecting(selector) = &mut self.phase else {
            return None;
        };
        Some((selector, self.session.capture()?))
    }

    /// The file the capture was last saved to.
    pub fn saved_path(&self) -> Option<&Path> {
        self.saved.as_deref()
    }

    /// True once after an editor opened, so a hidden window can come back.
    pub fn take_editor_opened(&mut self) -> bool {
        std::mem::take(&mut self.editor_opened)
    }

    /// True once after a save or copy that the settings say should end the application.
    pub fn take_quit(&mut self) -> bool {
        std::mem::take(&mut self.quit)
    }

    /// Begins a capture. The window must be hidden while the progress is not `Idle`.
    pub fn start(&mut self, request: CaptureRequest) {
        self.abandon_selection();
        self.phase = if self.settings().capture_on_click {
            Phase::WaitingForClick(request)
        } else {
            self.settling(request)
        };
    }

    pub fn start_mode(&mut self) {
        self.start(CaptureRequest::new(self.mode));
    }

    /// Repeats the last region capture without selecting again. `false` when there was none.
    pub fn start_last_region(&mut self) -> bool {
        let Some(region) = self.session.last_region() else {
            return false;
        };
        self.start(CaptureRequest::new(CaptureMode::Region(region)));
        true
    }

    /// The click that ends the wait of `Progress::WaitingForClick`.
    pub fn clicked(&mut self) {
        let Phase::WaitingForClick(request) = self.phase else {
            return;
        };
        self.phase = self.settling(request);
    }

    /// Lets the user drag an area on the overlay, such as the one to record. The capture and its
    /// editor stay as they are; the area arrives through [`Workflow::take_picked_region`].
    pub fn pick_region(&mut self) {
        self.abandon_selection();
        self.picking = true;
        let options = CaptureOptions {
            delay_ms: 0,
            ..self.settings().capture_options()
        };
        let request = CaptureRequest::new(ModeChoice::Region.mode()).with_options(options);
        self.phase = self.settling(request);
    }

    pub fn take_picked_region(&mut self) -> Option<Rect> {
        self.picked.take()
    }

    pub fn monitors(&self) -> Vec<Monitor> {
        self.session.monitors()
    }

    pub fn pointer(&self) -> Option<Point> {
        self.session.pointer()
    }

    fn settling(&self, request: CaptureRequest) -> Phase {
        Phase::Settling {
            request,
            since: self.clock.now(),
        }
    }

    /// Stops pending work. A desktop snapshot that was only taken to select from must not stay in the history.
    fn abandon_selection(&mut self) {
        self.picking = false;
        if matches!(self.phase, Phase::Selecting(_)) {
            self.session.drop_current();
        }
        self.session.cancel();
    }

    /// Stops what is pending. Returns a notice when there was something to stop.
    pub fn cancel(&mut self) -> Option<Notice> {
        let pending = !matches!(self.phase, Phase::Idle);
        self.abandon_selection();
        self.phase = Phase::Idle;
        pending.then(|| Notice::info(tr("notice.cancelled", &[])))
    }

    /// Drops the capture and its editor.
    pub fn discard(&mut self) {
        self.session.discard();
        self.phase = Phase::Idle;
        self.editor = None;
        self.saved = None;
    }

    /// Advances the countdown and collects results. Call it every frame.
    pub fn tick(&mut self) -> Vec<Notice> {
        self.settle();
        let events = self.session.tick();
        events
            .into_iter()
            .flat_map(|event| self.on_event(event))
            .collect()
    }

    fn settle(&mut self) {
        let Phase::Settling { request, since } = self.phase else {
            return;
        };
        if self.clock.now().saturating_sub(since) < HIDE_SETTLE {
            return;
        }
        let interactive = is_interactive(&request.mode);
        let mode = if interactive {
            CaptureMode::FullScreen
        } else {
            request.mode
        };
        self.session
            .request_capture(CaptureRequest { mode, ..request });
        self.phase = Phase::Running { interactive };
    }

    fn on_event(&mut self, event: SessionEvent) -> Vec<Notice> {
        let interactive = matches!(self.phase, Phase::Running { interactive: true });
        match event {
            SessionEvent::Failed(_) => {
                self.phase = Phase::Idle;
                vec![Notice::error(event.message())]
            }
            SessionEvent::Captured { .. } if interactive => {
                self.begin_selection();
                Vec::new()
            }
            SessionEvent::Captured { .. } => {
                self.phase = Phase::Idle;
                self.deliver()
            }
        }
    }

    fn begin_selection(&mut self) {
        let Some(desktop) = self.session.capture().map(|c| c.origin) else {
            self.phase = Phase::Idle;
            return;
        };
        let selector = RegionSelector::new(desktop).with_last(self.session.last_region());
        self.phase = Phase::Selecting(selector);
    }

    /// Crops the snapshot to the region the user confirmed and finishes the capture.
    pub fn confirm_region(&mut self, region: Rect) -> Vec<Notice> {
        if !matches!(self.phase, Phase::Selecting(_)) {
            return Vec::new();
        }
        self.phase = Phase::Idle;
        if std::mem::take(&mut self.picking) {
            self.session.drop_current();
            self.picked = Some(region);
            return Vec::new();
        }
        match self.session.select_region(region) {
            Ok(_) => self.deliver(),
            Err(err) => {
                self.session.drop_current();
                vec![Notice::error(SessionEvent::Failed(err).message())]
            }
        }
    }

    fn deliver(&mut self) -> Vec<Notice> {
        let Some(capture) = self.session.capture() else {
            return Vec::new();
        };
        let image = capture.image.clone();
        let document = Document::default();
        let source = Source {
            base: &image,
            document: &document,
            title: capture.title.as_deref(),
        };
        let settings = self.session.settings();
        let results = self.output.apply(settings.after_capture, settings, &source);
        self.editor = None;
        self.saved = None;
        results
            .into_iter()
            .filter_map(|result| self.record(result, &image))
            .collect()
    }

    fn record(
        &mut self,
        result: Result<Outcome, OutputError>,
        image: &image::RgbaImage,
    ) -> Option<Notice> {
        if matches!(result, Ok(Outcome::EditorRequested)) {
            self.editor = Some(Editor::new(image.clone()));
            self.editor_opened = true;
            return None;
        }
        self.report(result)
    }

    fn report(&mut self, result: Result<Outcome, OutputError>) -> Option<Notice> {
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(err) => return Some(Notice::error(err.message())),
        };
        let mut notice = Notice::info(outcome.message());
        match &outcome {
            Outcome::Saved(path) => {
                self.saved = Some(path.clone());
                notice.folder = path.parent().map(Path::to_path_buf);
                self.quit |= self.settings().quit_after_output;
            }
            Outcome::ImageCopied => self.quit |= self.settings().quit_after_output,
            _ => {}
        }
        Some(notice)
    }

    fn export<T>(
        &mut self,
        run: impl FnOnce(&Output, &Settings, &Source) -> Result<T, OutputError>,
        outcome: impl FnOnce(T) -> Outcome,
    ) -> Option<Notice> {
        let editor = self.editor.as_ref()?;
        let title = self.session.capture().and_then(|c| c.title.as_deref());
        let source = Source {
            base: editor.base(),
            document: editor.document(),
            title,
        };
        let result = run(&self.output, self.session.settings(), &source).map(outcome);
        self.report(result)
    }

    pub fn save(&mut self) -> Option<Notice> {
        self.export(|out, settings, source| out.save(settings, source), |o| o)
    }

    pub fn save_as(&mut self, path: &Path) -> Option<Notice> {
        self.export(
            |out, settings, source| out.save_as(settings, source, path),
            |o| o,
        )
    }

    pub fn copy_image(&mut self) -> Option<Notice> {
        self.export(|out, _, source| out.copy_image(source), |o| o)
    }

    fn with_saved(
        &mut self,
        run: impl FnOnce(&Output, &Path) -> Result<Outcome, OutputError>,
    ) -> Option<Notice> {
        let path = self.saved.clone()?;
        let result = run(&self.output, &path);
        self.report(result)
    }

    pub fn copy_path(&mut self) -> Option<Notice> {
        self.with_saved(|out, path| out.copy_path(path))
    }

    pub fn open_folder(&mut self) -> Option<Notice> {
        self.with_saved(|out, path| out.open_folder(path))
    }

    pub fn open_with(&mut self, app: &str) -> Option<Notice> {
        self.with_saved(|out, path| out.open_with(path, app))
    }

    /// Opens `dir` for a clicked notice.
    pub fn open_dir(&self, dir: &Path) -> Option<Notice> {
        let result = self.output.open_dir(dir);
        result.err().map(|err| Notice::error(err.message()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{ClipboardError, ClipboardSink};
    use crate::clock::{FixedWallClock, ManualClock};
    use crate::output::Launcher;
    use ferroshot_core::capture::sys::mock::MockBackend;
    use ferroshot_core::naming::DateTimeParts;
    use ferroshot_core::settings::AfterCapture;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Instant;

    #[derive(Default)]
    struct Log {
        images: usize,
        texts: Vec<String>,
        folders: Vec<PathBuf>,
    }

    struct Fake(Rc<RefCell<Log>>);

    impl ClipboardSink for Fake {
        fn set_image(&self, _: &image::RgbaImage) -> Result<(), ClipboardError> {
            self.0.borrow_mut().images += 1;
            Ok(())
        }

        fn set_text(&self, text: &str) -> Result<(), ClipboardError> {
            self.0.borrow_mut().texts.push(text.to_owned());
            Ok(())
        }
    }

    impl Launcher for Fake {
        fn open_folder(&self, dir: &Path) -> Result<(), OutputError> {
            self.0.borrow_mut().folders.push(dir.to_path_buf());
            Ok(())
        }

        fn open_with(&self, _: &Path, _: &str) -> Result<(), OutputError> {
            Ok(())
        }
    }

    const NOW: DateTimeParts = DateTimeParts {
        year: 2026,
        month: 1,
        day: 2,
        hour: 3,
        minute: 4,
        second: 5,
    };

    struct Rig {
        flow: Workflow,
        clock: ManualClock,
        log: Rc<RefCell<Log>>,
        dir: tempfile::TempDir,
    }

    fn rig(backend: MockBackend, edit: impl FnOnce(&mut Settings)) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = Settings {
            save_dir: dir.path().to_path_buf(),
            ..Settings::default()
        };
        edit(&mut settings);
        let log = Rc::new(RefCell::new(Log::default()));
        let output = Output::new(
            Box::new(Fake(log.clone())),
            Box::new(Fake(log.clone())),
            Box::new(FixedWallClock(NOW)),
        );
        let clock = ManualClock::default();
        let session = Session::new(Box::new(backend), settings);
        let flow = Workflow::new(session, output, Arc::new(clock.clone()));
        Rig {
            flow,
            clock,
            log,
            dir,
        }
    }

    fn run_until_idle(rig: &mut Rig) -> Vec<Notice> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut notices = Vec::new();
        rig.clock.advance_ms(HIDE_SETTLE.as_millis() as u64);
        while Instant::now() < deadline {
            notices.extend(rig.flow.tick());
            if matches!(rig.flow.progress(), Progress::Idle | Progress::Selecting) {
                return notices;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("capture did not finish");
    }

    #[test]
    fn the_window_stays_hidden_for_the_settle_time_before_capturing() {
        let mut rig = rig(MockBackend::single(), |_| {});
        rig.flow.start_mode();
        assert_eq!(rig.flow.progress(), Progress::Settling);
        rig.clock.advance_ms(100);
        rig.flow.tick();
        assert_eq!(rig.flow.progress(), Progress::Settling);
        run_until_idle(&mut rig);
        assert!(rig.flow.editor().is_some());
    }

    #[test]
    fn the_editor_opens_and_asks_for_a_hidden_window_to_return() {
        let mut rig = rig(MockBackend::single(), |_| {});
        rig.flow.start_mode();
        run_until_idle(&mut rig);
        assert!(rig.flow.take_editor_opened());
        assert!(!rig.flow.take_editor_opened());
        assert_eq!(rig.flow.editor().unwrap().base().dimensions(), (1280, 720));
    }

    #[test]
    fn a_save_after_capture_skips_the_editor_and_reports_the_file() {
        let mut rig = rig(MockBackend::single(), |s| {
            s.after_capture = AfterCapture::Save
        });
        rig.flow.start_mode();
        let notices = run_until_idle(&mut rig);
        assert!(rig.flow.editor().is_none());
        assert_eq!(notices.len(), 1);
        assert!(rig.flow.saved_path().unwrap().starts_with(rig.dir.path()));
        assert_eq!(notices[0].folder.as_deref(), Some(rig.dir.path()));
    }

    #[test]
    fn quit_after_output_is_requested_once_after_a_save() {
        let mut rig = rig(MockBackend::single(), |s| s.quit_after_output = true);
        rig.flow.start_mode();
        run_until_idle(&mut rig);
        assert!(!rig.flow.take_quit());
        rig.flow.copy_image().unwrap();
        assert!(rig.flow.take_quit());
        assert!(!rig.flow.take_quit());
        assert_eq!(rig.log.borrow().images, 1);
    }

    #[test]
    fn path_actions_wait_for_a_saved_file() {
        let mut rig = rig(MockBackend::single(), |_| {});
        rig.flow.start_mode();
        run_until_idle(&mut rig);
        assert!(rig.flow.copy_path().is_none());
        rig.flow.save().unwrap();
        rig.flow.copy_path().unwrap();
        rig.flow.open_folder().unwrap();
        let log = rig.log.borrow();
        assert_eq!(log.texts.len(), 1);
        assert_eq!(log.folders, vec![rig.dir.path().to_path_buf()]);
    }

    #[test]
    fn a_region_capture_selects_on_a_snapshot_then_crops() {
        let mut rig = rig(MockBackend::single(), |_| {});
        rig.flow.set_mode(crate::mode::ModeChoice::Region.mode());
        rig.flow.start_mode();
        run_until_idle(&mut rig);
        assert_eq!(rig.flow.progress(), Progress::Selecting);
        let (_, desktop) = rig.flow.selection().unwrap();
        assert_eq!(desktop.origin, Rect::new(0, 0, 1280, 720));
        let notices = rig.flow.confirm_region(Rect::new(10, 10, 100, 50));
        assert!(notices.is_empty());
        assert_eq!(rig.flow.editor().unwrap().base().dimensions(), (100, 50));
        assert_eq!(rig.flow.progress(), Progress::Idle);
    }

    #[test]
    fn cancelling_the_selection_returns_to_idle_without_an_editor() {
        let mut rig = rig(MockBackend::single(), |_| {});
        rig.flow
            .start(CaptureRequest::new(crate::mode::ModeChoice::Region.mode()));
        run_until_idle(&mut rig);
        assert!(rig.flow.cancel().is_some());
        assert_eq!(rig.flow.progress(), Progress::Idle);
        assert!(rig.flow.editor().is_none());
        assert!(rig.flow.cancel().is_none());
    }

    #[test]
    fn starting_again_during_the_selection_drops_the_snapshot_from_the_history() {
        let mut rig = rig(MockBackend::single(), |_| {});
        let region = CaptureRequest::new(crate::mode::ModeChoice::Region.mode());
        rig.flow.start(region);
        run_until_idle(&mut rig);
        assert_eq!(rig.flow.session.history().len(), 1);
        rig.flow.start(region);
        assert_eq!(rig.flow.session.history().len(), 0);
        rig.flow.cancel();
        assert_eq!(rig.flow.session.history().len(), 0);
    }

    #[test]
    fn a_window_capture_names_the_file_after_the_window_title() {
        let mut rig = rig(MockBackend::single(), |s| {
            s.after_capture = AfterCapture::Save;
            s.filename_template = "%T".into();
        });
        rig.flow.set_mode(CaptureMode::ActiveWindow);
        rig.flow.start_mode();
        run_until_idle(&mut rig);
        let saved = rig.flow.saved_path().unwrap();
        assert_eq!(saved, rig.dir.path().join("Mock Window.png"));
    }

    #[test]
    fn the_editor_save_uses_the_window_title_too() {
        let mut rig = rig(MockBackend::single(), |s| s.filename_template = "%T".into());
        rig.flow.set_mode(CaptureMode::ActiveWindow);
        rig.flow.start_mode();
        run_until_idle(&mut rig);
        rig.flow.save().unwrap();
        assert!(rig.dir.path().join("Mock Window.png").exists());
    }

    #[test]
    fn a_failed_capture_is_reported_and_leaves_the_flow_idle() {
        let mut rig = rig(MockBackend::new(Vec::new(), None), |_| {});
        rig.flow.set_mode(CaptureMode::CurrentMonitor);
        rig.flow.start_mode();
        let notices = run_until_idle(&mut rig);
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].level, Level::Error);
    }

    #[test]
    fn waiting_for_a_click_hides_first_then_captures() {
        let mut rig = rig(MockBackend::single(), |s| s.capture_on_click = true);
        rig.flow.start_mode();
        assert_eq!(rig.flow.progress(), Progress::WaitingForClick);
        rig.flow.clicked();
        assert_eq!(rig.flow.progress(), Progress::Settling);
        run_until_idle(&mut rig);
        assert!(rig.flow.editor().is_some());
    }

    #[test]
    fn the_mode_is_remembered_only_when_the_setting_says_so() {
        let mut rig = rig(MockBackend::single(), |_| {});
        assert!(rig.flow.set_mode(CaptureMode::ActiveWindow));
        assert_eq!(rig.flow.settings().default_mode, CaptureMode::ActiveWindow);
        let mut forgetful = rig_without_memory();
        assert!(!forgetful.flow.set_mode(CaptureMode::ActiveWindow));
        assert_eq!(forgetful.flow.mode(), CaptureMode::ActiveWindow);
        assert_eq!(
            forgetful.flow.settings().default_mode,
            CaptureMode::FullScreen
        );
    }

    #[test]
    fn a_new_default_mode_in_the_settings_becomes_the_current_mode() {
        let mut rig = rig(MockBackend::single(), |_| {});
        let settings = Settings {
            default_mode: CaptureMode::CurrentMonitor,
            ..rig.flow.settings().clone()
        };
        rig.flow.update_settings(settings.clone());
        assert_eq!(rig.flow.mode(), CaptureMode::CurrentMonitor);
        rig.flow.set_mode(CaptureMode::ActiveWindow);
        rig.flow.update_settings(Settings {
            quality: 70,
            ..rig.flow.settings().clone()
        });
        assert_eq!(rig.flow.mode(), CaptureMode::ActiveWindow);
    }

    fn rig_without_memory() -> Rig {
        rig(MockBackend::single(), |s| s.remember_mode = false)
    }

    #[test]
    fn picking_a_region_reports_it_and_captures_nothing() {
        let mut rig = rig(MockBackend::single(), |_| {});
        rig.flow.pick_region();
        run_until_idle(&mut rig);
        assert_eq!(rig.flow.progress(), Progress::Selecting);
        let region = Rect::new(10, 10, 100, 50);
        assert!(rig.flow.confirm_region(region).is_empty());
        assert_eq!(rig.flow.take_picked_region(), Some(region));
        assert_eq!(rig.flow.take_picked_region(), None);
        assert!(rig.flow.editor().is_none());
    }

    #[test]
    fn discard_forgets_the_capture() {
        let mut rig = rig(MockBackend::single(), |_| {});
        rig.flow.start_mode();
        run_until_idle(&mut rig);
        rig.flow.save().unwrap();
        rig.flow.discard();
        assert!(rig.flow.editor().is_none());
        assert!(rig.flow.saved_path().is_none());
    }
}
