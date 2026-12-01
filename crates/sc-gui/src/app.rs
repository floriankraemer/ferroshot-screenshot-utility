use crate::action::Action;
use crate::command::Keymap;
use crate::{theme, views};
use eframe::egui::{Context, ViewportCommand};
use sc_app::Session;
use sc_app::i18n::{self, Language, t, tr};
use sc_core::capture::{CaptureMode, default_backend};
use sc_core::settings::Settings;

pub struct App {
    session: Session,
    keymap: Keymap,
    status: String,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, settings: Settings) -> Self {
        i18n::set_language(Language::from_code(&settings.language).unwrap_or_default());
        theme::apply(&cc.egui_ctx, &theme::find(&settings.theme));
        Self {
            keymap: Keymap::resolve(&settings.keymap),
            session: Session::new(default_backend(), settings),
            status: String::new(),
        }
    }

    fn execute(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::Capture(mode) => self.capture(&mode),
            Action::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            other => log::debug!("{other:?} has no handler yet"),
        }
    }

    fn capture(&mut self, mode: &CaptureMode) {
        self.status = match self.session.take(mode) {
            Ok(capture) => {
                let (w, h) = (capture.origin.w.to_string(), capture.origin.h.to_string());
                tr("notice.captured", &[("w", &w), ("h", &h)])
            }
            Err(err) => tr("notice.capture_failed", &[("reason", &err.to_string())]),
        };
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let pressed = self.keymap.pressed(&ctx).map(|command| command.action());
        let clicked = views::welcome::show(ui, &self.status);
        if let Some(action) = pressed.or(clicked) {
            self.execute(&ctx, action);
        }
    }
}

pub fn window_title() -> &'static str {
    t("app.name")
}
