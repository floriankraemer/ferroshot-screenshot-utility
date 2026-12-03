use super::form::{choice, grid, row};
use super::group::{Form, Group};
use super::tab::Tab;
use egui::{DragValue, Ui};
use ferroshot_app::i18n::{t, tn};
use ferroshot_app::mode::ModeChoice;
use ferroshot_core::settings::{MAX_DELAY_MS, Settings};

pub const TRIGGER: Group = Group {
    tab: Tab::Capture,
    title: "settings.group.trigger",
    terms: || {
        vec![
            "settings.default_mode",
            "settings.delay",
            "capture.on_click",
        ]
    },
    show: trigger,
};

pub const CONTENT: Group = Group {
    tab: Tab::Capture,
    title: "settings.group.content",
    terms: || {
        vec![
            "settings.include_pointer",
            "settings.include_decorations",
            "settings.include_shadow",
        ]
    },
    show: content,
};

fn trigger(ui: &mut Ui, f: &mut Form) {
    grid(ui, "capture", |ui| {
        row(ui, t("settings.default_mode"), |ui| mode(ui, f.settings));
        row(ui, t("settings.delay"), |ui| delay(ui, f.settings));
    });
    ui.checkbox(&mut f.settings.capture_on_click, t("capture.on_click"));
}

fn content(ui: &mut Ui, f: &mut Form) {
    let settings = &mut *f.settings;
    ui.checkbox(&mut settings.include_pointer, t("settings.include_pointer"));
    ui.checkbox(
        &mut settings.include_decorations,
        t("settings.include_decorations"),
    );
    ui.checkbox(&mut settings.include_shadow, t("settings.include_shadow"));
}

fn mode(ui: &mut Ui, settings: &mut Settings) -> egui::Response {
    let current = ModeChoice::of(&settings.default_mode);
    let mut picked = current;
    let options = ModeChoice::ALL.map(|c| (c, t(c.label_key()).to_owned()));
    let response = choice(ui, "default-mode", &mut picked, &options);
    if picked != current {
        settings.default_mode = picked.mode();
    }
    response
}

fn delay(ui: &mut Ui, settings: &mut Settings) -> egui::Response {
    let mut secs = settings.delay_ms / 1000;
    let spinner = DragValue::new(&mut secs)
        .range(0..=MAX_DELAY_MS / 1000)
        .custom_formatter(|n, _| tn("settings.delay_value", n as u64, &[]))
        .custom_parser(|text| text.split_whitespace().next()?.parse().ok());
    let response = ui.add_enabled(!settings.capture_on_click, spinner);
    if secs != settings.delay_ms / 1000 {
        settings.delay_ms = secs * 1000;
    }
    response
}
