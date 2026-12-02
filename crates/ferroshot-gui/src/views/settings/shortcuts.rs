use crate::command::{BindingError, COMMANDS, Def, check};
use egui::{TextEdit, Ui};
use ferroshot_app::i18n::{t, tr};
use ferroshot_core::settings::Settings;
use std::collections::BTreeMap;

/// What the user typed for each command, valid or not.
pub type Typed = BTreeMap<&'static str, String>;

pub fn typed_from(settings: &Settings) -> Typed {
    COMMANDS
        .iter()
        .map(|def| (def.id, current(def, settings)))
        .collect()
}

fn current(def: &Def, settings: &Settings) -> String {
    let bound = settings.keymap.get(def.id);
    bound.map_or(def.default, String::as_str).to_owned()
}

pub fn show(ui: &mut Ui, settings: &mut Settings, typed: &mut Typed, global_supported: bool) {
    ui.strong(t("shortcut.global"));
    if !global_supported {
        ui.colored_label(ui.visuals().warn_fg_color, t("shortcut.wayland"));
    }
    rows(ui, settings, typed, true);
    ui.add_space(8.0);
    ui.strong(t("shortcut.window"));
    rows(ui, settings, typed, false);
}

fn rows(ui: &mut Ui, settings: &mut Settings, typed: &mut Typed, global: bool) {
    let id = if global {
        "global-shortcuts"
    } else {
        "window-shortcuts"
    };
    egui::Grid::new(id)
        .num_columns(3)
        .spacing([16.0, 8.0])
        .show(ui, |ui| {
            for def in COMMANDS.iter().filter(|def| def.global == global) {
                row(ui, def, settings, typed);
            }
        });
}

fn row(ui: &mut Ui, def: &Def, settings: &mut Settings, typed: &mut Typed) {
    let label = ui.label(t(def.title));
    let text = typed.entry(def.id).or_default();
    let edit = ui
        .add(TextEdit::singleline(text).desired_width(200.0))
        .labelled_by(label.id);
    if edit.changed() {
        apply(def, text, settings);
    }
    let verdict = check(def, text, &settings.keymap);
    show_error(ui, verdict, text);
    if ui.button(t("shortcut.reset")).clicked() {
        *text = def.default.to_owned();
        settings.keymap.remove(def.id);
    }
    ui.end_row();
}

/// A valid text is stored; a text equal to the default is not stored at all.
fn apply(def: &Def, text: &str, settings: &mut Settings) {
    if check(def, text, &settings.keymap).is_err() {
        return;
    }
    if text.trim() == def.default {
        settings.keymap.remove(def.id);
        return;
    }
    settings
        .keymap
        .insert(def.id.to_owned(), text.trim().to_owned());
}

fn show_error(ui: &mut Ui, verdict: Result<(), BindingError>, text: &str) {
    let message = match verdict {
        Ok(()) => return,
        Err(BindingError::Invalid) => t("shortcut.invalid").to_owned(),
        Err(BindingError::Conflict(title)) => {
            tr("hotkey.conflict", &[("key", text), ("other", t(title))])
        }
    };
    ui.colored_label(ui.visuals().error_fg_color, message);
}
