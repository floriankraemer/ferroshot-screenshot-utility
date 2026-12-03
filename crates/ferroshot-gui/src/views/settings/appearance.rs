use super::form::{choice, grid, row};
use super::group::{Form, Group};
use super::tab::Tab;
use crate::theme;
use egui::Ui;
use ferroshot_app::i18n::{Language, t};

pub const INTERFACE: Group = Group {
    tab: Tab::Appearance,
    title: "settings.group.interface",
    terms: || vec!["settings.theme", "settings.language"],
    show: interface,
};

fn language_label(language: Language) -> String {
    match language {
        Language::System => t("language.system").to_owned(),
        other => other.native_name().to_owned(),
    }
}

fn interface(ui: &mut Ui, f: &mut Form) {
    let settings = &mut *f.settings;
    grid(ui, "appearance", |ui| {
        row(ui, t("settings.theme"), |ui| {
            let themes = theme::choices();
            let mut id = themes
                .iter()
                .map(|(id, _)| *id)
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
