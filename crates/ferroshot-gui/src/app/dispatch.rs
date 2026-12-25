//! Carries out the actions the views, shortcuts, tray and hotkeys raise.

use super::App;
use super::shell::Event;
use crate::action::{Action, Options, RecordAction};
use crate::command::Keymap;
use crate::fonts;
use crate::system::dialogs::Picked;
use crate::system::tray::TrayEvent;
use crate::theme;
use crate::views::editor::EditorViewState;
use crate::views::settings::SettingsView;
use egui::Context;
use ferroshot_app::i18n::{self, Language};
use ferroshot_app::launch::Launch;
use ferroshot_app::mode::ModeChoice;
use ferroshot_app::output::filename_preview;
use ferroshot_app::session::CaptureRequest;
use ferroshot_app::workflow::{Notice, Progress};
use ferroshot_core::settings::Settings;

impl App {
    pub(super) fn execute(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::TakeScreenshot => self.flow.start_mode(),
            Action::Capture(mode) => self.flow.start(CaptureRequest::new(mode)),
            Action::SetMode(choice) => self.set_mode(choice),
            Action::SetOptions(options) => self.set_options(options),
            Action::Save
            | Action::SaveAs
            | Action::CopyToClipboard
            | Action::CopyPath
            | Action::OpenFolder
            | Action::OpenWith => self.export(ctx, action),
            Action::Discard => self.discard(),
            Action::Cancel => self.cancel(ctx),
            Action::Undo | Action::Redo | Action::SelectTool(_) => self.edit(action),
            Action::OpenSettings => self.open_settings(),
            Action::PickSaveFolder => self.pick_save_folder(),
            Action::Record(action) => self.record_action(action),
            Action::Export(action) => self.export_action(action),
            Action::RefreshDevices => self.recording.refresh_devices(),
            Action::PickRecordingFolder => self.pick_recording_folder(),
            Action::ApplySettings => self.apply_settings(ctx),
            Action::CloseSettings => self.views.settings = None,
            Action::Quit => self.quit(ctx),
            Action::ConfirmRegion(region) => {
                let notices = self.flow.confirm_region(region);
                self.announce(ctx, notices);
            }
            Action::CancelRegion => self.cancel(ctx),
            Action::Clicked => self.flow.clicked(),
        }
    }

    pub(super) fn on_shell_event(&mut self, ctx: &Context, event: Event) {
        match event {
            Event::Activate(args) => self.activate(args),
            Event::Tray(tray) => self.on_tray(ctx, tray),
            Event::Hotkey(command) => self.execute(ctx, command.action()),
            Event::Picked(picked) => self.on_picked(ctx, picked),
        }
    }

    /// A second launch starts the capture its flags ask for, else it brings the window to the front.
    fn activate(&mut self, args: Vec<String>) {
        let (launch, unknown) = Launch::parse(args);
        for argument in unknown {
            log::warn!("ignored command line argument {argument}");
        }
        match launch.request(self.flow.settings()) {
            Some(request) => self.flow.start(request),
            None => self.window.show(),
        }
    }

    fn on_tray(&mut self, ctx: &Context, event: TrayEvent) {
        match event {
            TrayEvent::Toggle => self.window.toggle(),
            TrayEvent::Open => self.window.show(),
            TrayEvent::Capture(choice) => self.execute(ctx, Action::Capture(choice.mode())),
            TrayEvent::Record => self.record_action(RecordAction::Toggle),
            TrayEvent::PauseRecording => self.record_action(RecordAction::TogglePause),
            TrayEvent::Quit => self.quit(ctx),
        }
    }

    fn on_picked(&mut self, ctx: &Context, picked: Picked) {
        match picked {
            Picked::SaveFolder(dir) => {
                if let Some(view) = &mut self.views.settings {
                    view.set_save_dir(dir);
                }
            }
            Picked::RecordingFolder(dir) => {
                if let Some(view) = &mut self.views.settings {
                    view.set_recording_dir(dir);
                }
            }
            Picked::SaveAs(path) => {
                let notice = self.flow.save_as(&path);
                self.announce(ctx, notice.into_iter().collect());
            }
            Picked::Project(project) => self.recording.open_project(project),
            Picked::Program(program) => {
                let notice = self.flow.open_with(&program.to_string_lossy());
                self.announce(ctx, notice.into_iter().collect());
            }
        }
    }

    fn set_mode(&mut self, choice: ModeChoice) {
        if self.flow.set_mode(choice.mode()) {
            self.persist_settings();
        }
    }

    fn set_options(&mut self, options: Options) {
        let mut settings = self.flow.settings().clone();
        options.write_to(&mut settings);
        self.flow.update_settings(settings);
        self.persist_settings();
    }

    fn export(&mut self, ctx: &Context, action: Action) {
        let notice = match action {
            Action::Save => self.flow.save(),
            Action::SaveAs => return self.ask_save_as(),
            Action::CopyToClipboard => self.flow.copy_image(),
            Action::CopyPath => self.flow.copy_path(),
            Action::OpenFolder => self.flow.open_folder(),
            _ => return self.shell.dialogs().pick_program(),
        };
        self.announce(ctx, notice.into_iter().collect());
    }

    fn ask_save_as(&self) {
        let settings = self.flow.settings();
        let name = filename_preview(settings, "");
        self.shell.dialogs().save_as(&settings.save_dir, &name);
    }

    fn discard(&mut self) {
        self.flow.discard();
        self.views.editor = EditorViewState::new();
    }

    /// Escape calls off a recording that has not started and stops a capture in progress; with
    /// nothing in progress it drops the capture.
    fn cancel(&mut self, ctx: &Context) {
        if self.recording.cancel() {
            return;
        }
        if self.flow.progress() == Progress::Idle {
            return self.discard();
        }
        let notice = self.flow.cancel();
        self.announce(ctx, notice.into_iter().collect());
    }

    fn edit(&mut self, action: Action) {
        let Some(editor) = self.flow.editor_mut() else {
            return;
        };
        match action {
            Action::Undo => {
                editor.undo();
            }
            Action::Redo => {
                editor.redo();
            }
            Action::SelectTool(tool) => editor.set_tool(tool),
            _ => {}
        }
    }

    fn open_settings(&mut self) {
        let global = self.shell.has_global_hotkeys();
        let settings = self.flow.settings().clone();
        self.views.settings = Some(SettingsView::new(settings, global));
        self.recording.refresh_capabilities();
        self.recording.refresh_devices();
    }

    fn pick_recording_folder(&self) {
        self.shell
            .dialogs()
            .pick_recording_folder(&self.recording.settings().save_dir);
    }

    fn pick_save_folder(&self) {
        self.shell
            .dialogs()
            .pick_save_folder(&self.flow.settings().save_dir);
    }

    fn apply_settings(&mut self, ctx: &Context) {
        let Some(view) = &self.views.settings else {
            return;
        };
        let new = view.settings().clone();
        let old = self.flow.settings().clone();
        self.flow.update_settings(new.clone());
        self.persist_settings();
        self.react_to_changes(ctx, &old, &new);
    }

    fn react_to_changes(&mut self, ctx: &Context, old: &Settings, new: &Settings) {
        if new.keymap != old.keymap {
            self.keymap = Keymap::resolve(&new.keymap);
            let notices = self.shell.rebind(&new.keymap);
            self.announce(ctx, notices);
        }
        if new.language != old.language {
            self.apply_language(ctx);
        }
        if new.theme != old.theme {
            self.apply_theme(ctx);
        }
    }

    /// Switches the texts and, when the language needs it, the fonts that can draw them.
    pub(super) fn apply_language(&mut self, ctx: &Context) {
        let language = Language::from_code(&self.flow.settings().language).unwrap_or_default();
        i18n::set_language(language);
        let cjk = language.cjk();
        if cjk != self.cjk_font {
            fonts::apply(ctx, cjk);
            self.cjk_font = cjk;
        }
    }

    pub(super) fn apply_theme(&mut self, ctx: &Context) {
        self.system_theme = ctx.system_theme();
        let theme = theme::resolve(&self.flow.settings().theme, self.system_theme);
        theme::apply(ctx, &theme);
    }

    fn persist_settings(&mut self) {
        self.recording.update_settings(self.flow.settings().clone());
        let Some(path) = &self.settings_path else {
            return;
        };
        if let Err(err) = self.flow.settings().save_to(path) {
            let text =
                ferroshot_app::i18n::tr("notice.save_failed", &[("reason", &err.to_string())]);
            self.pending.push(Notice::error(text));
        }
    }
}
