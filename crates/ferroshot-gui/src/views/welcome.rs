use super::CONTENT_PADDING;
use egui::{Frame, Margin, RichText, Ui};
use ferroshot_app::i18n::t;

/// Shown while there is no capture to edit.
pub fn show(ui: &mut Ui) {
    Frame::NONE
        .inner_margin(Margin::same(CONTENT_PADDING))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() / 3.0);
                ui.label(RichText::new(t("app.name")).heading());
                ui.label(t("welcome.hint"));
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn the_hint_tells_what_to_do() {
        let harness = Harness::new_ui(show);
        assert!(harness.query_by_label(t("welcome.hint")).is_some());
    }
}
