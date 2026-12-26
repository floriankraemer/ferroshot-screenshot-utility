//! Recording: what the recording actions do, and what follows from the session's reports.

use super::App;
use crate::action::{ExportAction, RecordAction};
use crate::system::notify;
use crate::views::export::ExportView;
use crate::views::record_bar;
use egui::Context;
use ferroshot_app::i18n::t;
use ferroshot_app::recording::{Opened, RecordChoice, RecordingEvent, RecordingState};
use ferroshot_app::workflow::{Notice, Progress};
use ferroshot_core::geometry::Monitor;
use ferroshot_record::{Summary, Target};
use std::path::PathBuf;
use std::time::Duration;

impl App {
    pub(super) fn record_action(&mut self, action: RecordAction) {
        match action {
            RecordAction::Toggle => self.toggle_recording(),
            RecordAction::TogglePause => self.recording.toggle_pause(),
            RecordAction::ToggleKeys => self.recording.toggle_keys(),
            RecordAction::Choose(choice) => self.choice = choice,
            RecordAction::RefreshTargets => self.monitors = self.listed_monitors(),
        }
    }

    fn toggle_recording(&mut self) {
        match self.recording.state() {
            RecordingState::Idle => self.begin_recording(),
            RecordingState::CountingDown | RecordingState::Starting => {
                self.recording.cancel();
            }
            RecordingState::Recording | RecordingState::Paused => self.recording.stop(),
            RecordingState::Saving | RecordingState::Exporting => {}
        }
    }

    fn begin_recording(&mut self) {
        if self.flow.progress() != Progress::Idle {
            return;
        }
        if self.choice == RecordChoice::Region {
            return self.flow.pick_region();
        }
        match self.chosen_target() {
            Some(target) => self.record(target),
            None => {
                let text = t("record.notice.no_monitor").to_owned();
                self.pending.push(Notice::error(text));
            }
        }
    }

    pub(super) fn listed_monitors(&self) -> Vec<Monitor> {
        if self.portal_picks_source {
            return Vec::new();
        }
        self.flow.monitors()
    }

    fn chosen_target(&self) -> Option<Target> {
        let pointer = self.flow.pointer();
        let target = self.choice.target(&self.listed_monitors(), pointer);
        let fallback = self.portal_picks_source.then_some(Target::Monitor(0));
        target.or(fallback)
    }

    /// The other windows would end up in the video, so they close.
    fn record(&mut self, target: Target) {
        self.views.settings = None;
        self.views.export = None;
        self.recording.start(target);
    }

    /// Starts the recording of a selected region and takes in what the session reports.
    pub(super) fn tick_recording(&mut self) -> Vec<RecordingEvent> {
        if let Some(region) = self.flow.take_picked_region() {
            self.record(Target::Region(region));
        }
        let events = self.recording.tick();
        for event in &events {
            self.follow_up(event);
        }
        events
    }

    fn follow_up(&mut self, event: &RecordingEvent) {
        match event {
            RecordingEvent::Saved(summary) => self.offer_export(summary),
            RecordingEvent::ProjectOpened(opened) => self.offer_opened(opened),
            _ => {}
        }
    }

    /// A recording started while the project was being read keeps the screen to itself.
    fn offer_opened(&mut self, opened: &Opened) {
        if self.recording.is_idle() && !self.quit_pending {
            self.show_export(opened.video.clone(), opened.project.clone());
            self.window.show();
        }
    }

    fn offer_export(&mut self, summary: &Summary) {
        if summary.project.is_none() || self.quit_pending {
            return;
        }
        self.open_export();
        self.window.show();
    }

    fn open_export(&mut self) {
        let Some(last) = self.recording.last() else {
            return;
        };
        let Some(project) = last.project.clone() else {
            return;
        };
        self.show_export(last.path.clone(), project);
    }

    fn show_export(&mut self, video: PathBuf, project: PathBuf) {
        let style = self.recording.settings().clone();
        self.views.export = Some(ExportView::new(video, project, style));
    }

    fn pick_project(&self) {
        if self.recording.is_idle() {
            let start = &self.recording.settings().save_dir;
            self.shell.dialogs().pick_project(start);
        }
    }

    pub(super) fn export_action(&mut self, action: ExportAction) {
        match action {
            ExportAction::Open => self.open_export(),
            ExportAction::Browse => self.pick_project(),
            ExportAction::Start => self.start_export(),
            ExportAction::Close => self.views.export = None,
        }
    }

    fn start_export(&mut self) {
        let Some(view) = &self.views.export else {
            return;
        };
        self.recording.export(
            view.video.clone(),
            view.project.clone(),
            view.style.clone(),
            view.delete_project,
        );
    }

    /// A toast would be minimized with the window, or end up in the video, so while recording the
    /// notices go to the system.
    pub(super) fn announce_recording(&mut self, ctx: &Context, events: &[RecordingEvent]) {
        let notices: Vec<Notice> = events.iter().filter_map(RecordingEvent::notice).collect();
        if self.recording.wants_window_out_of_the_way() {
            notices.iter().for_each(notify::send);
            return;
        }
        self.announce(ctx, notices);
    }

    /// Ends the application once a running recording or export is on disk.
    pub(super) fn quit(&mut self, ctx: &Context) {
        if self.recording.shutdown() {
            return self.window.quit(ctx);
        }
        self.quit_pending = true;
    }

    pub(super) fn quit_when_finalized(&mut self, ctx: &Context) {
        if self.quit_pending && self.recording.is_idle() {
            self.quit_pending = false;
            self.window.quit(ctx);
        }
    }

    pub(super) fn record_model(&self) -> record_bar::Model {
        let session = &self.recording;
        let shows_keys = session.settings().keys.show;
        let exportable = session.last().is_some_and(|last| last.project.is_some());
        record_bar::Model {
            state: session.state(),
            choice: self.choice,
            monitors: self.monitors.clone(),
            window_target: session.capabilities().is_none_or(|c| c.window_target),
            elapsed: session.elapsed(),
            remaining: session.remaining().unwrap_or(Duration::ZERO),
            keys_visible: shows_keys.then(|| session.keys_visible()),
            export_progress: session.export_progress().unwrap_or(0.0),
            exportable,
        }
    }
}
