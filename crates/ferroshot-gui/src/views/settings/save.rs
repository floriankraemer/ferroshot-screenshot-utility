use super::CONTROL_HEIGHT;
use super::FIELD_WIDTH;
use super::form::{choice, grid, row};
use super::group::{Form, Group};
use super::tab::Tab;
use crate::action::Action;
use egui::{Align2, Response, Slider, TextEdit, Ui, vec2};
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

pub const OUTPUT: Group = Group {
    tab: Tab::Save,
    title: "settings.output",
    terms: || {
        vec![
            "settings.save_dir",
            "settings.filename_template",
            "save.preview",
            "settings.filename_help",
        ]
    },
    show: output,
};

pub const FORMAT: Group = Group {
    tab: Tab::Save,
    title: "settings.format",
    terms: || vec!["settings.quality"],
    show: format,
};

fn output(ui: &mut Ui, f: &mut Form) {
    let settings = &mut *f.settings;
    grid(ui, "save", |ui| {
        row(ui, t("settings.save_dir"), |ui| {
            folder(ui, &settings.save_dir, f.actions)
        });
        row(ui, t("settings.filename_template"), |ui| {
            let field = TextEdit::singleline(&mut settings.filename_template)
                .desired_width(FIELD_WIDTH)
                .min_size(vec2(0.0, CONTROL_HEIGHT))
                .align(Align2::LEFT_CENTER);
            ui.add(field)
        });
        let preview = filename_preview(settings, t("app.name"));
        row(ui, t("save.preview"), |ui| ui.label(preview));
    });
    ui.weak(t("settings.filename_help"));
}

fn format(ui: &mut Ui, f: &mut Form) {
    let settings = &mut *f.settings;
    grid(ui, "format", |ui| {
        let formats = FORMATS.map(|format| (format, format.extension().to_uppercase()));
        row(ui, t("settings.format"), |ui| {
            choice(ui, "format", &mut settings.format, &formats)
        });
        quality(ui, settings);
    });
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
