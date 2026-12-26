//! The recording tab: preview, video, pointer and keys. Audio is in `audio.rs`.

use super::form::{choice, grid, row};
use super::group::{Form, Group};
use super::style::{self, input_blocked};
use super::tab::Tab;
use super::{CONTROL_HEIGHT, FIELD_WIDTH};
use crate::action::Action;
use egui::{Align2, Response, TextEdit, Ui, vec2};
use ferroshot_app::clock::{LocalWallClock, WallClock};
use ferroshot_app::i18n::t;
use ferroshot_app::recording::{PERMISSION_COVERS_CLICKS, name_preview};
use ferroshot_core::settings::recording::{EffectsMode, RecordingSettings};
use ferroshot_record::InputAccess;
use std::path::Path;

pub const PREVIEW: Group = Group {
    tab: Tab::Recording,
    title: "record.settings.preview",
    terms: Vec::new,
    show: preview,
};

pub const VIDEO: Group = Group {
    tab: Tab::Recording,
    title: "record.settings.video",
    terms: || {
        vec![
            "record.settings.save_dir",
            "record.settings.filename_template",
            "record.settings.fps",
            "record.settings.effects_mode",
            "record.settings.wayland_remember",
        ]
    },
    show: video,
};

pub const CURSOR: Group = Group {
    tab: Tab::Recording,
    title: "record.settings.cursor",
    terms: || {
        vec![
            "record.settings.highlight",
            "record.settings.click_animation",
            "record.settings.click_colour",
            "record.settings.click_sound",
        ]
    },
    show: cursor,
};

pub const KEYS: Group = Group {
    tab: Tab::Recording,
    title: "record.settings.keys",
    terms: || {
        vec![
            "record.settings.show_keys",
            "record.settings.anchor",
            "record.settings.key_style",
            "record.settings.wayland_access",
        ]
    },
    show: keys,
};

fn preview(ui: &mut Ui, f: &mut Form) {
    let recording = &f.settings.recording;
    f.preview.show(ui, recording.cursor, recording.keys);
}

fn video(ui: &mut Ui, f: &mut Form) {
    let recording = &mut f.settings.recording;
    grid(ui, "record-video", |ui| {
        row(ui, t("record.settings.save_dir"), |ui| {
            folder(ui, &recording.save_dir, f.actions)
        });
        format_rows(ui, recording);
        // Last, so the placeholder help below the grid sits under the template it explains.
        file_name_rows(ui, recording);
    });
    ui.weak(t("settings.filename_help"));
    let software = f
        .recording
        .capabilities
        .is_some_and(|c| !c.hardware_encoder);
    if software {
        ui.weak(t("record.settings.software_only"));
    }
    if cfg!(target_os = "linux") {
        let remember = &mut f.settings.recording.wayland_remember_screen;
        ui.checkbox(remember, t("record.settings.wayland_remember"));
    }
}

fn file_name_rows(ui: &mut Ui, recording: &mut RecordingSettings) {
    row(ui, t("record.settings.filename_template"), |ui| {
        let field = TextEdit::singleline(&mut recording.filename_template)
            .desired_width(FIELD_WIDTH)
            .min_size(vec2(0.0, CONTROL_HEIGHT))
            .align(Align2::LEFT_CENTER);
        ui.add(field)
    });
    let preview = name_preview(recording, &LocalWallClock.now());
    row(ui, t("save.preview"), |ui| ui.label(preview));
}

fn format_rows(ui: &mut Ui, recording: &mut RecordingSettings) {
    let rates = [(30, "30".to_owned()), (60, "60".to_owned())];
    row(ui, t("record.settings.fps"), |ui| {
        choice(ui, "record-fps", &mut recording.fps, &rates)
    });
    let modes = [
        (EffectsMode::BurnedIn, t("record.settings.burned_in").into()),
        (
            EffectsMode::SeparateLayer,
            t("record.settings.separate_layer").into(),
        ),
    ];
    row(ui, t("record.settings.effects_mode"), |ui| {
        choice(ui, "record-effects", &mut recording.effects_mode, &modes)
    });
}

fn folder(ui: &mut Ui, dir: &Path, actions: &mut Vec<Action>) -> Response {
    let line = ui.horizontal_wrapped(|ui| {
        ui.label(dir.display().to_string());
        ui.button(t("save.choose_folder")).clicked()
    });
    if line.inner {
        actions.push(Action::PickRecordingFolder);
    }
    line.response
}

fn blocked(f: &Form) -> Option<&'static str> {
    let access = f.recording.capabilities.map(|c| c.input_events);
    input_blocked(access, f.settings.recording.wayland_input_access)
}

fn cursor(ui: &mut Ui, f: &mut Form) {
    let reason = blocked(f);
    let cursor = &mut f.settings.recording.cursor;
    style::cursor_rows(ui, cursor, reason.is_none());
    style::sound_rows(ui, cursor, reason.is_none());
    if let Some(reason) = reason {
        ui.weak(t(reason));
    }
}

fn keys(ui: &mut Ui, f: &mut Form) {
    let reason = blocked(f);
    let recording = &mut f.settings.recording;
    style::show_keys(ui, &mut recording.keys, reason.is_none());
    ui.add_enabled_ui(reason.is_none(), |ui| {
        style::key_rows(ui, &mut recording.keys)
    });
    if let Some(reason) = reason {
        ui.weak(t(reason));
    }
    let access = f.recording.capabilities.map(|c| c.input_events);
    if access == Some(InputAccess::NeedsPermission) && !PERMISSION_COVERS_CLICKS {
        ui.weak(t("record.settings.needs_permission"));
    }
    ui.separator();
    wayland_access(ui, f);
}

/// Whether the Wayland opt-in can be switched, and what to say below it. One already on can always
/// be turned off. `wayland_permission` tells whether a missing permission means `/dev/input`.
pub(super) fn opt_in(
    access: Option<InputAccess>,
    opted_in: bool,
    wayland_permission: bool,
) -> (bool, Option<&'static str>) {
    match access {
        None => (opted_in, None),
        Some(InputAccess::NeedsOptIn) => (true, None),
        Some(InputAccess::NeedsPermission) if wayland_permission => {
            (true, Some("record.settings.input_group"))
        }
        Some(_) => {
            let note = (!opted_in).then_some("record.settings.opt_in_not_needed");
            (opted_in, note)
        }
    }
}

/// Reading `/dev/input` exposes every keystroke, so the risk is spelled out next to the switch.
fn wayland_access(ui: &mut Ui, f: &mut Form) {
    let access = f.recording.capabilities.map(|c| c.input_events);
    let opted_in = &mut f.settings.recording.wayland_input_access;
    let (offered, note) = opt_in(access, *opted_in, PERMISSION_COVERS_CLICKS);
    let label = t("record.settings.wayland_access");
    ui.add_enabled(offered, egui::Checkbox::new(opted_in, label));
    ui.colored_label(
        ui.visuals().warn_fg_color,
        t("record.settings.wayland_risk"),
    );
    if let Some(note) = note {
        ui.weak(t(note));
    }
}
