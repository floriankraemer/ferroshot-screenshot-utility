//! The rows that style the pointer effects and the key display, shared by the recording settings and
//! the export dialog.

use super::form::{choice, grid, row};
use super::{CONTROL_HEIGHT, ROW_GAP};
use egui::{Checkbox, Slider, Ui, vec2};
use ferroshot_app::i18n::t;
use ferroshot_core::settings::recording::{Anchor, CursorEffects, KeyFilter, KeyOverlay, KeyStyle};
use ferroshot_record::InputAccess;

/// The control sizes of an option page, so that labels and controls line up.
pub fn page_metrics(ui: &mut Ui) {
    let spacing = ui.spacing_mut();
    spacing.item_spacing = vec2(8.0, ROW_GAP);
    spacing.interact_size.y = CONTROL_HEIGHT;
    spacing.icon_spacing = 6.0;
}

/// Why clicks and keys cannot be recorded, as a catalog key; `None` when they can, or when that is
/// not known yet.
pub fn input_blocked(access: Option<InputAccess>, opted_in: bool) -> Option<&'static str> {
    match access? {
        InputAccess::Available | InputAccess::NeedsPermission => None,
        InputAccess::NeedsOptIn if opted_in => None,
        InputAccess::NeedsOptIn => Some("record.settings.needs_opt_in"),
        InputAccess::Unavailable => Some("record.settings.input_unavailable"),
    }
}

fn percent(ui: &mut Ui, value: &mut u32, min: u32, enabled: bool) -> egui::Response {
    ui.add_enabled(enabled, Slider::new(value, min..=100).suffix(" %"))
}

/// The pointer effects that are drawn into the video.
pub fn cursor_rows(ui: &mut Ui, cursor: &mut CursorEffects, clicks_available: bool) {
    ui.checkbox(&mut cursor.highlight, t("record.settings.highlight"));
    grid(ui, "cursor-highlight", |ui| highlight_rows(ui, cursor));
    click_rows(ui, cursor, clicks_available);
}

fn highlight_rows(ui: &mut Ui, cursor: &mut CursorEffects) {
    let on = cursor.highlight;
    row(ui, t("record.settings.highlight_colour"), |ui| {
        ui.add_enabled_ui(on, |ui| ui.color_edit_button_srgb(&mut cursor.colour.0))
            .inner
    });
    row(ui, t("record.settings.highlight_opacity"), |ui| {
        percent(ui, &mut cursor.opacity, 0, on)
    });
    row(ui, t("record.settings.highlight_radius"), |ui| {
        ui.add_enabled(on, Slider::new(&mut cursor.radius, 8..=200))
    });
}

/// A switch that needs input events. One already on can still be turned off without them.
fn input_switch(ui: &mut Ui, value: &mut bool, label: &str, available: bool) {
    let enabled = available || *value;
    ui.add_enabled(enabled, Checkbox::new(value, label));
}

fn click_rows(ui: &mut Ui, cursor: &mut CursorEffects, available: bool) {
    let animation = t("record.settings.click_animation");
    input_switch(ui, &mut cursor.click_animation, animation, available);
    grid(ui, "cursor-click", |ui| {
        row(ui, t("record.settings.click_colour"), |ui| {
            let response = ui.add_enabled_ui(cursor.click_animation, |ui| {
                ui.color_edit_button_srgb(&mut cursor.click_colour.0)
            });
            response.inner
        });
    });
}

/// The click sound, which goes into the audio while recording.
pub fn sound_rows(ui: &mut Ui, cursor: &mut CursorEffects, clicks_available: bool) {
    let sound = t("record.settings.click_sound");
    input_switch(ui, &mut cursor.click_sound, sound, clicks_available);
    grid(ui, "cursor-sound", |ui| {
        row(ui, t("record.settings.click_volume"), |ui| {
            percent(ui, &mut cursor.click_volume, 0, cursor.click_sound)
        });
    });
}

/// The switch that shows keys, with the privacy warning next to it.
pub fn show_keys(ui: &mut Ui, keys: &mut KeyOverlay, available: bool) {
    let label = t("record.settings.show_keys");
    input_switch(ui, &mut keys.show, label, available);
    ui.colored_label(ui.visuals().warn_fg_color, t("record.settings.privacy"));
}

pub fn key_rows(ui: &mut Ui, keys: &mut KeyOverlay) {
    let on = keys.show;
    ui.add_enabled_ui(on, |ui| {
        grid(ui, "keys", |ui| {
            key_choices(ui, keys);
            key_sliders(ui, keys);
        });
    });
}

fn key_choices(ui: &mut Ui, keys: &mut KeyOverlay) {
    let named = |key: &'static str| t(key).to_owned();
    let filters = [
        (
            KeyFilter::ShortcutsOnly,
            named("record.settings.shortcuts_only"),
        ),
        (KeyFilter::All, named("record.settings.all_keys")),
    ];
    row(ui, t("record.settings.filter"), |ui| {
        choice(ui, "key-filter", &mut keys.filter, &filters)
    });
    let anchors = [
        (Anchor::TopLeft, named("record.settings.top_left")),
        (Anchor::TopCentre, named("record.settings.top_centre")),
        (Anchor::TopRight, named("record.settings.top_right")),
        (Anchor::BottomLeft, named("record.settings.bottom_left")),
        (Anchor::BottomCentre, named("record.settings.bottom_centre")),
        (Anchor::BottomRight, named("record.settings.bottom_right")),
    ];
    row(ui, t("record.settings.anchor"), |ui| {
        choice(ui, "key-anchor", &mut keys.anchor, &anchors)
    });
    let styles = [
        (KeyStyle::Dark, named("record.settings.style_dark")),
        (KeyStyle::Light, named("record.settings.style_light")),
        (KeyStyle::Outline, named("record.settings.style_outline")),
    ];
    row(ui, t("record.settings.key_style"), |ui| {
        choice(ui, "key-style", &mut keys.style, &styles)
    });
}

fn key_sliders(ui: &mut Ui, keys: &mut KeyOverlay) {
    row(ui, t("record.settings.margin"), |ui| {
        ui.add(Slider::new(&mut keys.margin, 0..=1000).logarithmic(true))
    });
    row(ui, t("record.settings.key_size"), |ui| {
        ui.add(Slider::new(&mut keys.size, 16..=200))
    });
    row(ui, t("record.settings.key_opacity"), |ui| {
        percent(ui, &mut keys.opacity, 10, true)
    });
    row(ui, t("record.settings.display_ms"), |ui| {
        ui.add(Slider::new(&mut keys.display_ms, 200..=10_000).logarithmic(true))
    });
}
