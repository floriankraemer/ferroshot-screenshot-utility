//! The application: owns the capture workflow and the view states and executes the actions the views raise.

mod dispatch;
mod record;
mod shell;
mod window;

pub use shell::Shell;

use crate::action::{Action, Options};
use crate::command::Keymap;
use crate::system::notify;
use crate::theme;
use crate::views::editor::EditorViewState;
use crate::views::export::ExportView;
use crate::views::main_window::{self, Targets};
use crate::views::notifications::Toasts;
use crate::views::overlay::{self, OverlayViewState};
use crate::views::settings::{RecordingInfo, SettingsView};
use crate::views::{click_catcher, toolbar};
use eframe::egui::{CentralPanel, Color32, Context, Frame, Panel, Ui, ViewportCommand};
use ferroshot_app::i18n::{Language, t, tn};
use ferroshot_app::mode::ModeChoice;
use ferroshot_app::recording::{RecordChoice, RecordingSession, RecordingState};
use ferroshot_app::workflow::{Notice, Progress, Workflow};
use ferroshot_core::geometry::Monitor;
use std::path::PathBuf;
use std::time::Duration;
use window::Window;

/// How often a capture in progress is looked at while the window is hidden.
const PENDING_TICK: Duration = Duration::from_millis(50);
/// How often a running recording is looked at, which is also how often the elapsed time moves.
const RECORDING_TICK: Duration = Duration::from_millis(200);
/// A countdown at least this long is announced, because the hidden window shows nothing.
const ANNOUNCE_COUNTDOWN_MS: u64 = 2000;

pub struct Config {
    /// Where the settings are stored; `None` keeps them in memory.
    pub settings_path: Option<PathBuf>,
    pub start_hidden: bool,
    /// Wayland: the system dialog picks what is recorded, and listing monitors would take a screenshot.
    pub portal_picks_source: bool,
}

struct Views {
    editor: EditorViewState,
    overlay: OverlayViewState,
    settings: Option<SettingsView>,
    export: Option<ExportView>,
    toasts: Toasts,
}

pub struct App {
    flow: Workflow,
    recording: RecordingSession,
    /// What the record button and its shortcuts record.
    choice: RecordChoice,
    monitors: Vec<Monitor>,
    portal_picks_source: bool,
    quit_pending: bool,
    keymap: Keymap,
    shell: Shell,
    window: Window,
    views: Views,
    settings_path: Option<PathBuf>,
    system_theme: Option<eframe::egui::Theme>,
    /// Notices raised where no context was at hand; announced on the next pass.
    pending: Vec<Notice>,
    last_progress: Progress,
    overlay_open: bool,
    cjk_font: Option<Language>,
}

impl App {
    pub fn new(
        ctx: &Context,
        flow: Workflow,
        recording: RecordingSession,
        shell: Shell,
        config: Config,
    ) -> Self {
        recording.refresh_capabilities();
        let keymap = Keymap::resolve(&flow.settings().keymap);
        let mut app = Self {
            flow,
            recording,
            choice: RecordChoice::default(),
            monitors: Vec::new(),
            portal_picks_source: config.portal_picks_source,
            quit_pending: false,
            keymap,
            shell,
            window: Window::new(!config.start_hidden),
            views: Views {
                editor: EditorViewState::new(),
                overlay: OverlayViewState::new(),
                settings: None,
                export: None,
                toasts: Toasts::default(),
            },
            settings_path: config.settings_path,
            system_theme: None,
            pending: Vec::new(),
            last_progress: Progress::Idle,
            overlay_open: false,
            cjk_font: None,
        };
        // Listed up front: a list that grows while its popup is open is cut off at the old height.
        app.monitors = app.listed_monitors();
        app.apply_language(ctx);
        app.apply_theme(ctx);
        app
    }

    /// Queues notices from startup, such as hotkeys the system refused.
    pub fn announce_later(&mut self, notices: Vec<Notice>) {
        self.pending.extend(notices);
    }

    /// Shows the notices as toasts while the window is on screen, else as system notifications.
    fn announce(&mut self, ctx: &Context, notices: Vec<Notice>) {
        let now = ctx.input(|input| input.time);
        for notice in notices {
            if self.window.is_visible() {
                self.views.toasts.push(notice, now);
            } else {
                notify::send(&notice);
            }
        }
    }

    fn follow_system_theme(&mut self, ctx: &Context) {
        let follows = self.flow.settings().theme == theme::SYSTEM;
        if follows && ctx.system_theme() != self.system_theme {
            self.apply_theme(ctx);
        }
    }

    fn announce_countdown(&mut self) {
        let progress = self.flow.progress();
        let was_counting = matches!(self.last_progress, Progress::CountingDown { .. });
        self.last_progress = progress;
        let Progress::CountingDown { remaining_ms } = progress else {
            return;
        };
        if was_counting || remaining_ms < ANNOUNCE_COUNTDOWN_MS {
            return;
        }
        let secs = remaining_ms.div_ceil(1000);
        notify::send(&Notice::info(tn("state.counting_down", secs, &[])));
    }

    /// Each selection gets a fresh overlay state, and the snapshot textures are freed when it ends.
    fn restart_overlay_on_change(&mut self) {
        let selecting = self.flow.progress() == Progress::Selecting;
        if selecting != self.overlay_open {
            self.views.overlay = OverlayViewState::new();
            self.overlay_open = selecting;
        }
    }

    fn handle_close_request(&mut self, ctx: &Context) {
        let requested = ctx.input(|input| input.viewport().close_requested());
        if !requested || self.window.is_quitting() {
            return;
        }
        if self.shell.has_tray() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.window.hide();
        } else if !self.recording.is_idle() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.quit(ctx);
        }
    }

    /// With the window hidden and no tray to bring it back, nothing is left to wait for.
    fn quit_when_nothing_remains(&mut self, ctx: &Context) {
        let idle = self.flow.progress() == Progress::Idle && self.recording.is_idle();
        if idle && !self.window.wants_to_be_shown() && !self.shell.has_tray() {
            self.window.quit(ctx);
        }
    }

    fn draw_main(&mut self, ui: &mut Ui) -> Vec<Action> {
        let settings = self.flow.settings();
        let bar = toolbar::Model {
            mode: ModeChoice::of(&self.flow.mode()),
            options: Options::of(settings),
            record: self.record_model(),
        };
        let targets = Targets {
            capture: self.flow.editor().is_some(),
            saved_file: self.flow.saved_path().is_some(),
        };
        let fill = ui.visuals().panel_fill;
        let mut actions = Vec::new();
        Panel::top("capture")
            .frame(Frame::NONE.fill(fill))
            .show(ui, |ui| {
                actions.extend(toolbar::show(ui, &bar));
            });
        Panel::bottom("actions")
            .frame(Frame::NONE.fill(fill))
            .show(ui, |ui| {
                actions.extend(main_window::buttons(ui, targets));
            });
        CentralPanel::default()
            .frame(Frame::NONE.fill(fill))
            .show(ui, |ui| {
                let editor = self.flow.editor_mut();
                actions.extend(main_window::central(ui, editor, &mut self.views.editor));
            });
        actions
    }

    fn draw_children(&mut self, ctx: &Context) -> Vec<Action> {
        let mut actions = Vec::new();
        match self.flow.progress() {
            Progress::Selecting => {
                if let Some((selector, desktop)) = self.flow.selection() {
                    actions.extend(overlay::show(
                        ctx,
                        selector,
                        desktop,
                        &mut self.views.overlay,
                    ));
                }
            }
            Progress::WaitingForClick => actions.extend(click_catcher::show(ctx)),
            Progress::Idle => actions.extend(self.draw_dialogs(ctx)),
            _ => {}
        }
        actions
    }

    fn draw_dialogs(&mut self, ctx: &Context) -> Vec<Action> {
        let mut actions = Vec::new();
        if let Some(settings) = &mut self.views.settings {
            settings.set_recording_info(RecordingInfo {
                capabilities: self.recording.capabilities(),
                devices: self.recording.devices(),
            });
            actions.extend(settings.show(ctx));
        }
        if let Some(export) = &mut self.views.export {
            actions.extend(export.show(ctx, self.recording.export_progress()));
        }
        actions
    }

    fn draw_toasts(&mut self, ctx: &Context) {
        let Some(folder) = self.views.toasts.show(ctx) else {
            return;
        };
        let notice = self.flow.open_dir(&folder);
        self.announce(ctx, notice.into_iter().collect());
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.follow_system_theme(ctx);
        for event in self.shell.poll() {
            self.on_shell_event(ctx, event);
        }
        let mut notices = std::mem::take(&mut self.pending);
        notices.extend(self.flow.tick());
        self.announce(ctx, notices);
        let recorded = self.tick_recording();
        self.announce_countdown();
        self.restart_overlay_on_change();
        if self.flow.take_editor_opened() {
            self.views.editor = EditorViewState::new();
            self.window.show();
        }
        if self.flow.take_quit() {
            self.quit(ctx);
        }
        self.handle_close_request(ctx);
        let progress = self.flow.progress();
        let recording = self.recording.wants_window_out_of_the_way();
        self.window.sync(ctx, progress, recording);
        self.announce_recording(ctx, &recorded);
        self.quit_when_finalized(ctx);
        self.quit_when_nothing_remains(ctx);
        self.keep_running(ctx, progress);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut actions = self.draw_main(ui);
        actions.extend(self.draw_children(&ctx));
        actions.extend(self.keymap.pressed(&ctx).map(|command| command.action()));
        self.draw_toasts(&ctx);
        for action in actions {
            self.execute(&ctx, action);
        }
    }

    fn clear_color(&self, _visuals: &eframe::egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }
}

impl App {
    fn keep_running(&self, ctx: &Context, progress: Progress) {
        if progress == Progress::Idle {
            return self.keep_recording_running(ctx);
        }
        ctx.request_repaint_after(PENDING_TICK);
        if window::needs_paint_while_hidden(progress) {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        }
    }
}

impl App {
    /// The recorder's workers and events do not wake the UI, so it looks for itself.
    fn keep_recording_running(&self, ctx: &Context) {
        let devices = self.views.settings.is_some() && self.recording.devices().is_none();
        // Workers do not wake the UI, so their answers are polled.
        let asking = devices || self.recording.is_opening();
        match self.recording.state() {
            RecordingState::Idle if !asking => {}
            RecordingState::Recording | RecordingState::Paused => {
                ctx.request_repaint_after(RECORDING_TICK);
            }
            _ => ctx.request_repaint_after(PENDING_TICK),
        }
    }
}

pub fn window_title() -> &'static str {
    t("app.name")
}

#[cfg(test)]
mod tests;
