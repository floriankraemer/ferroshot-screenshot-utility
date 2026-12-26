//! The audio group of the recording tab: which devices to record, how loud, and into which tracks.

use super::form::{choice, grid, row};
use super::group::{Form, Group};
use super::tab::Tab;
use crate::action::Action;
use crate::icons::{self, Icon};
use egui::{Slider, Ui};
use ferroshot_app::i18n::{t, tr};
use ferroshot_core::settings::recording::{AudioSettings, AudioSource, TrackLayout};
use ferroshot_record::{AudioDevice, AudioKind};

pub const AUDIO: Group = Group {
    tab: Tab::Recording,
    title: "record.settings.audio",
    terms: || {
        vec![
            "record.settings.devices",
            "record.settings.track_layout",
            "record.settings.click_track",
        ]
    },
    show: audio,
};

fn audio(ui: &mut Ui, f: &mut Form) {
    ui.horizontal_wrapped(|ui| {
        ui.label(t("record.settings.devices"));
        if icons::button(ui, Icon::Refresh, t("record.settings.refresh")).clicked() {
            f.actions.push(Action::RefreshDevices);
        }
    });
    let click_sound = f.settings.recording.cursor.click_sound;
    let settings = &mut f.settings.recording.audio;
    match &f.recording.devices {
        Some(devices) => device_list(ui, settings, devices),
        None => {
            ui.weak(t("record.settings.searching"));
        }
    }
    tracks(ui, settings, click_sound);
}

/// The backend names system audio in English, so a single such device is named by the catalog.
fn device_label(device: &AudioDevice, only_system: bool) -> String {
    let key = match device.kind {
        AudioKind::Microphone => "record.settings.microphone",
        AudioKind::System if only_system => {
            return t("record.settings.system_audio_only").to_owned();
        }
        AudioKind::System => "record.settings.system_audio",
    };
    tr(key, &[("name", &device.name)])
}

fn device_list(ui: &mut Ui, settings: &mut AudioSettings, devices: &[AudioDevice]) {
    let systems = devices.iter().filter(|d| d.kind == AudioKind::System);
    let only_system = systems.count() == 1;
    for device in devices {
        let label = device_label(device, only_system);
        let name = match device.kind {
            AudioKind::Microphone => &device.name,
            AudioKind::System => &label,
        };
        device_row(ui, settings, &device.id, &label, name);
    }
    let missing: Vec<String> = settings
        .devices
        .iter()
        .filter(|chosen| devices.iter().all(|d| d.id != chosen.id))
        .map(|chosen| chosen.id.clone())
        .collect();
    for id in &missing {
        let label = tr("record.settings.missing_device", &[("name", id)]);
        device_row(ui, settings, id, &label, id);
    }
    if devices.is_empty() {
        ui.weak(t("record.settings.no_devices"));
    }
}

/// A checkbox that selects the device and, while selected, its volume.
fn device_row(ui: &mut Ui, settings: &mut AudioSettings, id: &str, label: &str, name: &str) {
    let position = settings.devices.iter().position(|chosen| chosen.id == id);
    let mut selected = position.is_some();
    if ui.checkbox(&mut selected, label).changed() {
        toggle(settings, id, selected);
        return;
    }
    let Some(chosen) = position.and_then(|i| settings.devices.get_mut(i)) else {
        return;
    };
    ui.indent(id, |ui| {
        ui.horizontal(|ui| {
            let text = ui.label(tr("record.settings.volume", &[("name", name)]));
            ui.add(Slider::new(&mut chosen.volume, 0..=100).suffix(" %"))
                .labelled_by(text.id);
        });
    });
}

fn toggle(settings: &mut AudioSettings, id: &str, selected: bool) {
    settings.devices.retain(|chosen| chosen.id != id);
    if selected {
        settings.devices.push(AudioSource {
            id: id.to_owned(),
            ..AudioSource::default()
        });
    }
}

fn tracks(ui: &mut Ui, settings: &mut AudioSettings, click_sound: bool) {
    let layouts = [
        (TrackLayout::Mixed, t("record.settings.mixed").to_owned()),
        (
            TrackLayout::PerDevice,
            t("record.settings.per_device").to_owned(),
        ),
    ];
    grid(ui, "record-tracks", |ui| {
        row(ui, t("record.settings.track_layout"), |ui| {
            choice(ui, "record-layout", &mut settings.track_layout, &layouts)
        });
    });
    ui.add_enabled_ui(click_sound, |ui| {
        ui.checkbox(
            &mut settings.separate_click_track,
            t("record.settings.click_track"),
        );
    });
    if !click_sound {
        ui.weak(t("record.settings.needs_click_sound"));
    }
}
