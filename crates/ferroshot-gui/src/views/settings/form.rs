//! Building blocks the settings tabs share.

use egui::{ComboBox, Grid, Response, Ui};

/// A two column grid: labels on the left, controls on the right.
pub fn grid(ui: &mut Ui, id: &'static str, rows: impl FnOnce(&mut Ui)) {
    Grid::new(id)
        .num_columns(2)
        .spacing([16.0, 8.0])
        .show(ui, rows);
}

/// One grid row. The label names the control for screen readers.
pub fn row(ui: &mut Ui, label: &str, control: impl FnOnce(&mut Ui) -> Response) {
    let label = ui.label(label);
    control(ui).labelled_by(label.id);
    ui.end_row();
}

pub fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    salt: &'static str,
    value: &mut T,
    options: &[(T, String)],
) -> Response {
    let shown = options
        .iter()
        .find(|(candidate, _)| candidate == value)
        .map_or("", |(_, text)| text.as_str());
    ComboBox::from_id_salt(salt)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for (candidate, text) in options {
                ui.selectable_value(value, *candidate, text.as_str());
            }
        })
        .response
}
