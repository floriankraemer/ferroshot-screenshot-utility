use super::form::{choice, grid, row};
use crate::theme;
use egui::Ui;
use ferroshot_app::i18n::{Language, t};
use ferroshot_core::settings::Settings;

fn language_label(language: Language) -> String {
    match language {
        Language::System => t("language.system").to_owned(),
        other => other.native_name().to_owned(),
    }
}

pub fn show(ui: &mut Ui, settings: &mut Settings) {
    grid(ui, "appearance", |ui| {
        row(ui, t("settings.theme"), |ui| {
            let themes = theme::CHOICES.map(|id| (id, t(theme::label_key(id)).to_owned()));
            let mut id = theme::CHOICES
                .into_iter()
                .find(|id| *id == settings.theme)
                .unwrap_or(theme::DEFAULT_THEME);
            let response = choice(ui, "theme", &mut id, &themes);
            settings.theme = id.to_owned();
            response
        });
        row(ui, t("settings.language"), |ui| {
            let languages = Language::ALL.map(|l| (l, language_label(l)));
            let mut language = Language::from_code(&settings.language).unwrap_or_default();
            let response = choice(ui, "language", &mut language, &languages);
            settings.language = language.code().to_owned();
            response
        });
    });
}
