//! The strip above the preview: what to capture, the delay, the capture options and the button that starts it.

use super::{CONTENT_PADDING, control_row, record_bar};
use crate::action::{Action, Options};
use crate::icons::{self, Icon};
use egui::{ComboBox, DragValue, Frame, Margin, Ui};
use ferroshot_app::i18n::{t, tn};
use ferroshot_app::mode::ModeChoice;
use ferroshot_core::settings::MAX_DELAY_MS;

pub struct Model {
    pub mode: ModeChoice,
    pub options: Options,
    pub record: record_bar::Model,
}

pub fn show(ui: &mut Ui, model: &Model) -> Vec<Action> {
    let mut actions = Vec::new();
    let mut options = model.options;
    Frame::NONE
        .inner_margin(Margin::same(CONTENT_PADDING))
        .show(ui, |ui| {
            control_row(ui, |ui| {
                if icons::primary_button(ui, Icon::Camera, t("capture.take_new")).clicked() {
                    actions.push(Action::TakeScreenshot);
                }
                mode_picker(ui, model.mode, &mut actions);
                delay(ui, &mut options);
            });
            control_row(ui, |ui| switches(ui, &mut options));
            ui.separator();
            record_bar::show(ui, &model.record, &mut actions);
        });
    if options != model.options {
        actions.push(Action::SetOptions(options));
    }
    actions
}

fn mode_picker(ui: &mut Ui, current: ModeChoice, actions: &mut Vec<Action>) {
    let label = ui.label(t("mode.title"));
    let mut picked = current;
    ComboBox::from_id_salt("capture-mode")
        .selected_text(t(current.label_key()))
        .show_ui(ui, |ui| {
            for choice in ModeChoice::ALL {
                ui.selectable_value(&mut picked, choice, t(choice.label_key()));
            }
        })
        .response
        .labelled_by(label.id);
    if picked != current {
        actions.push(Action::SetMode(picked));
    }
}

fn delay(ui: &mut Ui, options: &mut Options) {
    let label = ui.label(t("settings.delay"));
    let max = MAX_DELAY_MS / 1000;
    let spinner = DragValue::new(&mut options.delay_secs)
        .range(0..=max)
        .custom_formatter(|secs, _| tn("settings.delay_value", secs as u64, &[]))
        .custom_parser(|text| text.split_whitespace().next()?.parse().ok());
    ui.add_enabled(!options.on_click, spinner)
        .labelled_by(label.id);
    ui.checkbox(&mut options.on_click, t("capture.on_click"));
}

fn switches(ui: &mut Ui, options: &mut Options) {
    ui.checkbox(&mut options.pointer, t("settings.include_pointer"));
    ui.checkbox(&mut options.decorations, t("settings.include_decorations"));
    ui.checkbox(&mut options.shadow, t("settings.include_shadow"));
    ui.checkbox(&mut options.quit_after, t("capture.quit_after"));
}

#[cfg(test)]
mod tests;
