use super::form::label;
use super::group::{Form, Group, Typed};
use super::tab::Tab;
use super::{COLUMN_GAP, CONTROL_HEIGHT, ROW_GAP};
use crate::command::{BindingError, COMMANDS, Def, check};
use egui::{Align2, TextEdit, Ui, vec2};
use ferroshot_app::i18n::{t, tr};
use ferroshot_core::settings::Settings;

const SHORTCUT_WIDTH: f32 = 200.0;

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

pub const GLOBAL: Group = Group {
    tab: Tab::Shortcuts,
    title: "shortcut.global",
    terms: || titles(true),
    show: global,
};

pub const WINDOW: Group = Group {
    tab: Tab::Shortcuts,
    title: "shortcut.window",
    terms: || titles(false),
    show: window,
};

fn titles(global: bool) -> Vec<&'static str> {
    let defs = COMMANDS.iter().filter(|def| def.global == global);
    defs.map(|def| def.title).collect()
}

fn global(ui: &mut Ui, f: &mut Form) {
    if !f.global_hotkeys {
        ui.colored_label(ui.visuals().warn_fg_color, t("shortcut.wayland"));
    }
    rows(ui, f.settings, f.typed, true);
}

fn window(ui: &mut Ui, f: &mut Form) {
    rows(ui, f.settings, f.typed, false);
}

fn rows(ui: &mut Ui, settings: &mut Settings, typed: &mut Typed, global: bool) {
    let id = if global {
        "global-shortcuts"
    } else {
        "window-shortcuts"
    };
    egui::Grid::new(id)
        .num_columns(3)
        .spacing([COLUMN_GAP, ROW_GAP])
        .show(ui, |ui| {
            for def in COMMANDS.iter().filter(|def| def.global == global) {
                row(ui, def, settings, typed);
            }
        });
}

fn row(ui: &mut Ui, def: &Def, settings: &mut Settings, typed: &mut Typed) {
    let label = label(ui, t(def.title));
    let text = typed.entry(def.id).or_default();
    let field = TextEdit::singleline(text)
        .desired_width(SHORTCUT_WIDTH)
        .min_size(vec2(0.0, CONTROL_HEIGHT))
        .align(Align2::LEFT_CENTER);
    let edit = ui.add(field).labelled_by(label.id);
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
