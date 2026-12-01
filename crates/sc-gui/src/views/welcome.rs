use super::CONTENT_PADDING;
use crate::action::Action;
use crate::command::CAPTURES;
use eframe::egui::{Frame, Margin, Ui};
use sc_app::i18n::t;

pub fn show(ui: &mut Ui, status: &str) -> Option<Action> {
    let mut raised = None;
    Frame::NONE
        .inner_margin(Margin::same(CONTENT_PADDING))
        .show(ui, |ui| {
            ui.heading(t("app.name"));
            ui.label(t("welcome.hint"));
            for command in CAPTURES {
                if ui.button(t(command.def().title)).clicked() {
                    raised = Some(command.action());
                }
            }
            ui.label(status);
        });
    raised
}
