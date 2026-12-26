//! The recording row of the main window: what to record and the button that starts it, or the
//! running recording with its controls.

use super::control_row;
use crate::action::{Action, ExportAction, RecordAction};
use crate::icons::{self, Icon};
use egui::{ComboBox, Ui};
use ferroshot_app::i18n::{t, tn, tr};
use ferroshot_app::recording::{RecordChoice, RecordingState};
use ferroshot_core::geometry::Monitor;
use std::time::Duration;

pub struct Model {
    pub state: RecordingState,
    pub choice: RecordChoice,
    pub monitors: Vec<Monitor>,
    /// Whether a single window can be recorded.
    pub window_target: bool,
    pub elapsed: Duration,
    /// Until the recording starts.
    pub remaining: Duration,
    /// Whether the key display is visible; `None` when the settings show no keys.
    pub keys_visible: Option<bool>,
    pub export_progress: f32,
    /// The last recording still has a project file to export from.
    pub exportable: bool,
}

pub fn show(ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
    control_row(ui, |ui| match model.state {
        RecordingState::Idle => idle(ui, model, actions),
        RecordingState::CountingDown => {
            let secs = model.remaining.as_millis().div_ceil(1000) as u64;
            waiting(ui, &tn("record.starts_in", secs, &[]), actions);
        }
        RecordingState::Starting => waiting(ui, t("record.starting"), actions),
        RecordingState::Recording => running(ui, model, false, actions),
        RecordingState::Paused => running(ui, model, true, actions),
        RecordingState::Saving => {
            ui.label(t("record.saving"));
        }
        RecordingState::Exporting => {
            let percent = (model.export_progress * 100.0).round().to_string();
            ui.label(tr("record.exporting", &[("n", &percent)]));
        }
    });
}

fn idle(ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
    if icons::button(ui, Icon::Record, t("record.record")).clicked() {
        actions.push(Action::Record(RecordAction::Toggle));
    }
    target_picker(ui, model, actions);
    if icons::button(ui, Icon::OpenFolder, t("record.open_project")).clicked() {
        actions.push(Action::Export(ExportAction::Browse));
    }
    if model.exportable && ui.button(t("record.open_export")).clicked() {
        actions.push(Action::Export(ExportAction::Open));
    }
}

fn choice_label(choice: RecordChoice, monitors: &[Monitor]) -> String {
    match choice {
        RecordChoice::CurrentMonitor => t("record.current_monitor").to_owned(),
        RecordChoice::Monitor(id) => {
            let found = monitors.iter().find(|monitor| monitor.id == id);
            let name = found.map_or_else(|| id.to_string(), |monitor| monitor.name.clone());
            tr("record.monitor", &[("name", &name)])
        }
        RecordChoice::Region => t("record.region").to_owned(),
        RecordChoice::ActiveWindow => t("record.active_window").to_owned(),
    }
}

fn target_picker(ui: &mut Ui, model: &Model, actions: &mut Vec<Action>) {
    let label = ui.label(t("record.target"));
    let mut picked = model.choice;
    let combo = ComboBox::from_id_salt("record-target")
        .selected_text(choice_label(model.choice, &model.monitors))
        .show_ui(ui, |ui| targets(ui, model, &mut picked));
    let response = combo.response.labelled_by(label.id);
    if response.clicked() {
        actions.push(Action::Record(RecordAction::RefreshTargets));
    }
    if picked != model.choice {
        actions.push(Action::Record(RecordAction::Choose(picked)));
    }
}

fn targets(ui: &mut Ui, model: &Model, picked: &mut RecordChoice) {
    let monitors = model.monitors.iter().map(|m| RecordChoice::Monitor(m.id));
    let first = [RecordChoice::CurrentMonitor].into_iter();
    for choice in first.chain(monitors).chain([RecordChoice::Region]) {
        ui.selectable_value(picked, choice, choice_label(choice, &model.monitors));
    }
    let window = RecordChoice::ActiveWindow;
    let text = choice_label(window, &model.monitors);
    ui.add_enabled_ui(model.window_target, |ui| {
        ui.selectable_value(picked, window, text)
            .on_disabled_hover_text(t("record.no_window_target"));
    });
}

fn waiting(ui: &mut Ui, text: &str, actions: &mut Vec<Action>) {
    ui.label(text);
    if icons::button(ui, Icon::Cancel, t("cmd.cancel")).clicked() {
        actions.push(Action::Record(RecordAction::Toggle));
    }
}

fn clock_text(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    let (hours, minutes, seconds) = (secs / 3600, secs / 60 % 60, secs % 60);
    if hours > 0 {
        return format!("{hours}:{minutes:02}:{seconds:02}");
    }
    format!("{minutes:02}:{seconds:02}")
}

fn running(ui: &mut Ui, model: &Model, paused: bool, actions: &mut Vec<Action>) {
    let (status, pause) = if paused {
        ("record.paused", "record.resume")
    } else {
        ("record.recording", "record.pause")
    };
    ui.strong(tr(status, &[("time", &clock_text(model.elapsed))]));
    if ui.button(t(pause)).clicked() {
        actions.push(Action::Record(RecordAction::TogglePause));
    }
    if icons::button(ui, Icon::Stop, t("record.stop")).clicked() {
        actions.push(Action::Record(RecordAction::Toggle));
    }
    let Some(visible) = model.keys_visible else {
        return;
    };
    let keys = if visible {
        "record.hide_keys"
    } else {
        "record.show_keys"
    };
    if ui.button(t(keys)).clicked() {
        actions.push(Action::Record(RecordAction::ToggleKeys));
    }
}

#[cfg(test)]
mod tests;
