//! The main window's body: the preview with its editor in the middle and the buttons for what to do with the capture below.

use super::{CONTENT_PADDING, editor, welcome};
use crate::action::Action;
use crate::icons::{Icon, Icons};
use editor::EditorViewState;
use egui::{Frame, Margin, Ui};
use sc_app::editor::Editor;
use sc_app::i18n::t;

/// What the buttons below the preview can act on.
#[derive(Clone, Copy, Debug)]
pub struct Targets {
    pub capture: bool,
    pub saved_file: bool,
}

pub fn central(
    ui: &mut Ui,
    editor: Option<&mut Editor>,
    state: &mut EditorViewState,
) -> Vec<Action> {
    match editor {
        Some(editor) => editor::show(ui, editor, state),
        None => {
            welcome::show(ui);
            Vec::new()
        }
    }
}

pub fn buttons(ui: &mut Ui, targets: Targets, icons: &mut Icons) -> Vec<Action> {
    let mut actions = Vec::new();
    Frame::NONE
        .inner_margin(Margin::same(CONTENT_PADDING))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let clicked = entries(targets)
                    .into_iter()
                    .filter(|entry| button(ui, icons, entry));
                actions.extend(clicked.map(|(_, _, _, action)| action));
            });
        });
    actions
}

type Entry = (Icon, &'static str, bool, Action);

fn button(ui: &mut Ui, icons: &mut Icons, (icon, key, enabled, _): &Entry) -> bool {
    let clicked = ui.add_enabled_ui(*enabled, |ui| icons.button(ui, *icon, t(key)).clicked());
    clicked.inner
}

fn entries(targets: Targets) -> [Entry; 9] {
    let (capture, saved) = (targets.capture, targets.saved_file);
    [
        (Icon::Save, "cmd.save", capture, Action::Save),
        (Icon::SaveAs, "cmd.save_as", capture, Action::SaveAs),
        (Icon::Copy, "cmd.copy", capture, Action::CopyToClipboard),
        (Icon::CopyPath, "cmd.copy_path", saved, Action::CopyPath),
        (
            Icon::OpenFolder,
            "cmd.open_folder",
            saved,
            Action::OpenFolder,
        ),
        (Icon::OpenWith, "cmd.open_with", saved, Action::OpenWith),
        (
            Icon::Camera,
            "cmd.new_capture",
            true,
            Action::TakeScreenshot,
        ),
        (Icon::Settings, "cmd.settings", true, Action::OpenSettings),
        (Icon::Discard, "command.discard", capture, Action::Discard),
    ]
}

#[cfg(test)]
mod tests;
