//! One module per screen region. Each renders state and returns the `Action`s the user raised.

/// Space around the content of every window and dialog.
pub const CONTENT_PADDING: i8 = 12;

/// The height of a button with an icon.
const CONTROL_ROW_HEIGHT: f32 = 22.0;

/// A row of controls that moves whole controls to the next line when they do not fit, and never
/// wraps a label inside one. Add disabled widgets with `add_enabled`: a child ui does not wrap.
pub fn control_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.scope(|ui| {
        // A row starts this tall; a label placed before the first button would sit too high.
        ui.spacing_mut().interact_size.y = CONTROL_ROW_HEIGHT;
        ui.horizontal_wrapped(|ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            add(ui);
        });
    });
}

pub mod click_catcher;
pub mod editor;
pub mod effects_preview;
pub mod export;
pub mod main_window;
pub mod notifications;
pub mod overlay;
pub mod record_bar;
pub mod selection;
pub mod settings;
pub mod tiles;
pub mod toolbar;
pub mod welcome;
