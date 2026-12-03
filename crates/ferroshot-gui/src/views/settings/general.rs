use super::form::{choice, grid, row};
use super::group::{Form, Group};
use super::tab::Tab;
use egui::Ui;
use ferroshot_app::i18n::t;
use ferroshot_core::settings::{AfterCapture, OnLaunch};

pub const LAUNCH: Group = Group {
    tab: Tab::General,
    title: "launch.title",
    terms: || vec!["general.remember_mode"],
    show: launch,
};

pub const AFTER: Group = Group {
    tab: Tab::General,
    title: "after.title",
    terms: || vec!["capture.quit_after"],
    show: after,
};

fn launch(ui: &mut Ui, f: &mut Form) {
    let launch = [
        (OnLaunch::ShowWindow, t("launch.show").to_owned()),
        (OnLaunch::TakeScreenshot, t("launch.take").to_owned()),
    ];
    grid(ui, "launch", |ui| {
        row(ui, t("launch.title"), |ui| {
            choice(ui, "on-launch", &mut f.settings.on_launch, &launch)
        });
    });
    ui.checkbox(&mut f.settings.remember_mode, t("general.remember_mode"));
}

fn after(ui: &mut Ui, f: &mut Form) {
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
    grid(ui, "after", |ui| {
        row(ui, t("after.title"), |ui| {
            choice(ui, "after-capture", &mut f.settings.after_capture, &after)
        });
    });
    ui.checkbox(&mut f.settings.quit_after_output, t("capture.quit_after"));
}
