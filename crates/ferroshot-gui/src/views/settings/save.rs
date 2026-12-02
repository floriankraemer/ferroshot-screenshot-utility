use super::form::{choice, grid, row};
use crate::action::Action;
use egui::{Response, Slider, TextEdit, Ui};
use ferroshot_app::i18n::t;
use ferroshot_app::output::filename_preview;
use ferroshot_core::encode::ImageFormat;
use ferroshot_core::settings::Settings;
use std::path::Path;

const FORMATS: [ImageFormat; 4] = [
    ImageFormat::Png,
    ImageFormat::Jpeg,
    ImageFormat::WebP,
    ImageFormat::Bmp,
];

fn has_quality(format: ImageFormat) -> bool {
    matches!(format, ImageFormat::Jpeg | ImageFormat::WebP)
}

pub fn show(ui: &mut Ui, settings: &mut Settings, actions: &mut Vec<Action>) {
    grid(ui, "save", |ui| {
        row(ui, t("settings.save_dir"), |ui| {
            folder(ui, &settings.save_dir, actions)
        });
        row(ui, t("settings.filename_template"), |ui| {
            ui.add(TextEdit::singleline(&mut settings.filename_template).desired_width(260.0))
        });
        let preview = filename_preview(settings, t("app.name"));
        row(ui, t("save.preview"), |ui| ui.label(preview));
        let formats = FORMATS.map(|format| (format, format.extension().to_uppercase()));
        row(ui, t("settings.format"), |ui| {
            choice(ui, "format", &mut settings.format, &formats)
        });
        quality(ui, settings);
    });
    ui.weak(t("settings.filename_help"));
}

fn folder(ui: &mut Ui, dir: &Path, actions: &mut Vec<Action>) -> Response {
    let line = ui.horizontal(|ui| {
        ui.label(dir.display().to_string());
        ui.button(t("save.choose_folder")).clicked()
    });
    if line.inner {
        actions.push(Action::PickSaveFolder);
    }
    line.response
}

fn quality(ui: &mut Ui, settings: &mut Settings) {
    let enabled = has_quality(settings.format);
    row(ui, t("settings.quality"), |ui| {
        ui.add_enabled(enabled, Slider::new(&mut settings.quality, 1..=100))
    });
}
