use super::form::{choice, grid, row};
use egui::Ui;
use ferroshot_app::i18n::t;
use ferroshot_core::settings::{AfterCapture, OnLaunch, Settings};

pub fn show(ui: &mut Ui, settings: &mut Settings) {
    grid(ui, "general", |ui| {
        let launch = [
            (OnLaunch::ShowWindow, t("launch.show").to_owned()),
            (OnLaunch::TakeScreenshot, t("launch.take").to_owned()),
        ];
        row(ui, t("launch.title"), |ui| {
            choice(ui, "on-launch", &mut settings.on_launch, &launch)
        });
        let after = [
            (AfterCapture::OpenEditor, t("after.open_editor").to_owned()),
            (AfterCapture::Save, t("after.save").to_owned()),
            (
                AfterCapture::CopyToClipboard,
                t("after.copy_to_clipboard").to_owned(),
            ),
            (
                AfterCapture::SaveAndCopy,
                t("after.save_and_copy").to_owned(),
            ),
        ];
        row(ui, t("after.title"), |ui| {
            choice(ui, "after-capture", &mut settings.after_capture, &after)
        });
    });
    ui.checkbox(&mut settings.remember_mode, t("general.remember_mode"));
    ui.checkbox(&mut settings.quit_after_output, t("capture.quit_after"));
}
