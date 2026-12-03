//! Building blocks the settings tabs share: page title, group boxes, label | control grids, sidebar rows.

use super::{COLUMN_GAP, CONTROL_HEIGHT, GROUP_GAP, LABEL_WIDTH, ROW_GAP, SIDEBAR_ROW};
use egui::{
    Align, Align2, ComboBox, Frame, Grid, Layout, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextStyle, Ui, WidgetInfo, vec2,
};

const GROUP_RADIUS: u8 = 6;
const ROW_RADIUS: f32 = 6.0;
const ROW_TEXT_INDENT: f32 = 10.0;

/// A page title.
pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).heading().strong());
    ui.add_space(4.0);
}

/// A bordered group with its title top-left inside, like a Qt group box.
pub fn group_box(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui)) {
    let border = ui.visuals().widgets.inactive.bg_fill;
    Frame::new()
        .stroke(Stroke::new(1.0, border))
        .corner_radius(GROUP_RADIUS)
        .inner_margin(super::GROUP_PADDING)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = ROW_GAP;
            ui.label(RichText::new(title).strong());
            add_contents(ui);
        });
    ui.add_space(GROUP_GAP);
}

/// A two column grid: labels on the left, controls on the right.
pub fn grid(ui: &mut Ui, id: &'static str, rows: impl FnOnce(&mut Ui)) {
    Grid::new(id)
        .num_columns(2)
        .spacing([COLUMN_GAP, ROW_GAP])
        .show(ui, rows);
}

/// A label cell of the common label width, vertically centered against a control row.
pub fn label(ui: &mut Ui, text: &str) -> Response {
    ui.allocate_ui_with_layout(
        vec2(LABEL_WIDTH, CONTROL_HEIGHT),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_size(vec2(LABEL_WIDTH, CONTROL_HEIGHT));
            ui.label(text)
        },
    )
    .inner
}

/// One grid row. The label names the control for screen readers.
pub fn row(ui: &mut Ui, text: &str, control: impl FnOnce(&mut Ui) -> Response) {
    let label = label(ui, text);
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
        .width(super::COMBO_WIDTH)
        .show_ui(ui, |ui| {
            for (candidate, text) in options {
                ui.selectable_value(value, *candidate, text.as_str());
            }
        })
        .response
}

/// A sidebar entry: full-width row, rounded fill when selected or hovered.
pub fn category_row(ui: &mut Ui, label: &str, selected: bool, dimmed: bool) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), SIDEBAR_ROW), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, label));
    let visuals = ui.visuals();
    let fill = if selected {
        Some(visuals.selection.bg_fill)
    } else if response.hovered() {
        Some(visuals.widgets.inactive.bg_fill)
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, ROW_RADIUS, fill);
    }
    if response.has_focus() {
        let stroke = ui.visuals().selection.stroke;
        ui.painter()
            .rect_stroke(rect, ROW_RADIUS, stroke, StrokeKind::Inside);
    }
    ui.painter().text(
        rect.left_center() + vec2(ROW_TEXT_INDENT, 0.0),
        Align2::LEFT_CENTER,
        label,
        TextStyle::Body.resolve(ui.style()),
        if dimmed {
            ui.visuals().weak_text_color()
        } else {
            ui.visuals().text_color()
        },
    );
    response
}
