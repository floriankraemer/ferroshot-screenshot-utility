//! The settings window: one tab per topic. Changes apply as they are made; the app stores them.

mod appearance;
mod capture;
mod form;
mod general;
mod save;
mod shortcuts;

use super::CONTENT_PADDING;
use crate::action::Action;
use egui::{Context, Frame, Margin, ScrollArea, Ui, ViewportBuilder, ViewportId};
use ferroshot_app::i18n::t;
use ferroshot_core::settings::Settings;
use shortcuts::Typed;
use std::path::PathBuf;

const WINDOW_SIZE: [f32; 2] = [680.0, 520.0];
const MIN_WINDOW_SIZE: [f32; 2] = [460.0, 320.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    General,
    Save,
    Capture,
    Shortcuts,
    Appearance,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Self::General,
        Self::Save,
        Self::Capture,
        Self::Shortcuts,
        Self::Appearance,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::General => t("settings.general"),
            Self::Save => t("cmd.save"),
            Self::Capture => t("settings.capture"),
            Self::Shortcuts => t("settings.shortcuts"),
            Self::Appearance => t("appearance.title"),
        }
    }
}

pub struct SettingsView {
    draft: Settings,
    applied: Settings,
    tab: Tab,
    typed: Typed,
    global_hotkeys: bool,
}

impl SettingsView {
    /// `global_hotkeys` tells whether the session can deliver global hotkeys at all.
    pub fn new(settings: Settings, global_hotkeys: bool) -> Self {
        Self {
            typed: shortcuts::typed_from(&settings),
            applied: settings.clone(),
            draft: settings,
            tab: Tab::General,
            global_hotkeys,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.draft
    }

    pub fn set_save_dir(&mut self, dir: PathBuf) {
        self.draft.save_dir = dir;
    }

    /// The window as its own native window.
    pub fn show(&mut self, ctx: &Context) -> Vec<Action> {
        let builder = ViewportBuilder::default()
            .with_title(t("settings.title"))
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size(MIN_WINDOW_SIZE);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("settings"), builder, |ui, _| {
            let mut actions = self.content(ui);
            if ui.input(|input| input.viewport().close_requested()) {
                actions.push(Action::CloseSettings);
            }
            actions
        })
    }

    pub fn content(&mut self, ui: &mut Ui) -> Vec<Action> {
        let mut actions = Vec::new();
        Frame::NONE
            .inner_margin(Margin::same(CONTENT_PADDING))
            .show(ui, |ui| {
                self.tab_bar(ui);
                ui.separator();
                ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| self.tab_body(ui, &mut actions));
            });
        if self.draft != self.applied {
            self.applied = self.draft.clone();
            actions.push(Action::ApplySettings);
        }
        actions
    }

    fn tab_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for tab in Tab::ALL {
                ui.selectable_value(&mut self.tab, tab, tab.label());
            }
        });
    }

    fn tab_body(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let settings = &mut self.draft;
        match self.tab {
            Tab::General => general::show(ui, settings),
            Tab::Save => save::show(ui, settings, actions),
            Tab::Capture => capture::show(ui, settings),
            Tab::Shortcuts => {
                shortcuts::show(ui, settings, &mut self.typed, self.global_hotkeys);
            }
            Tab::Appearance => appearance::show(ui, settings),
        }
    }
}

#[cfg(test)]
mod tests;
