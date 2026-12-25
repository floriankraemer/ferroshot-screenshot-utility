//! The settings window: a category list on the left, grouped options on the right.
//! Changes apply as they are made; the app stores them.

mod appearance;
mod audio;
mod capture;
mod form;
mod general;
mod group;
mod recording;
mod registry;
mod save;
mod shortcuts;
pub mod style;
mod tab;

use super::CONTENT_PADDING;
use crate::action::Action;
use crate::theme;
use crate::views::effects_preview::EffectsPreview;
use egui::{
    Align, Align2, Button, CentralPanel, Context, Frame, Key, Layout, Margin, Modifiers, Panel,
    RichText, ScrollArea, TextEdit, Ui, ViewportBuilder, ViewportId, vec2,
};
use ferroshot_app::i18n::{t, tr};
use ferroshot_core::settings::Settings;
use form::{category_row, group_box, title};
pub use group::RecordingInfo;
use group::{Form, Group, Typed};
use registry::GROUPS;
use std::path::PathBuf;
use tab::Tab;

const WINDOW_SIZE: [f32; 2] = [760.0, 540.0];
const MIN_WINDOW_SIZE: [f32; 2] = [600.0, 400.0];

/// Layout metrics: 4/8/12/16 px spacing and 26 px controls.
const SIDEBAR_WIDTH: f32 = 180.0;
const SIDEBAR_ROW: f32 = 26.0;
const CONTROL_HEIGHT: f32 = 26.0;
const GROUP_GAP: f32 = 12.0;
const GROUP_PADDING: i8 = 12;
const ROW_GAP: f32 = 8.0;
const COLUMN_GAP: f32 = 16.0;
const LABEL_WIDTH: f32 = 190.0;
const FIELD_WIDTH: f32 = 260.0;
const COMBO_WIDTH: f32 = 240.0;
const BUTTON_MIN_WIDTH: f32 = 84.0;
/// Room kept free on the right of a page for the scroll bar.
const SEARCH_GAP: f32 = 6.0;
const SCROLL_BAR_ROOM: f32 = 12.0;

pub struct SettingsView {
    draft: Settings,
    applied: Settings,
    tab: Tab,
    query: String,
    typed: Typed,
    global_hotkeys: bool,
    recording: RecordingInfo,
    preview: EffectsPreview,
}

impl SettingsView {
    /// `global_hotkeys` tells whether the session can deliver global hotkeys at all.
    pub fn new(settings: Settings, global_hotkeys: bool) -> Self {
        Self {
            typed: shortcuts::typed_from(&settings),
            applied: settings.clone(),
            draft: settings,
            tab: Tab::General,
            query: String::new(),
            global_hotkeys,
            recording: RecordingInfo::default(),
            preview: EffectsPreview::default(),
        }
    }

    pub fn set_recording_info(&mut self, info: RecordingInfo) {
        self.recording = info;
    }

    pub fn set_recording_dir(&mut self, dir: PathBuf) {
        self.draft.recording.save_dir = dir;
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
        self.handle_escape(ui);
        let style = ui.style().clone();
        let margin = Margin::same(CONTENT_PADDING);
        Panel::bottom("settings-footer")
            .frame(Frame::side_top_panel(&style).inner_margin(margin))
            .show(ui, |ui| footer(ui, &mut actions));
        Panel::left("settings-sidebar")
            .resizable(false)
            .exact_size(SIDEBAR_WIDTH)
            .frame(Frame::side_top_panel(&style).inner_margin(margin))
            .show(ui, |ui| self.sidebar(ui));
        CentralPanel::default()
            .frame(Frame::central_panel(&style).inner_margin(margin))
            .show(ui, |ui| self.page(ui, &mut actions));
        if self.draft != self.applied {
            self.applied = self.draft.clone();
            actions.push(Action::ApplySettings);
        }
        actions
    }

    fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        let search = TextEdit::singleline(&mut self.query)
            .hint_text(t("settings.search"))
            .desired_width(f32::INFINITY)
            .min_size(vec2(0.0, CONTROL_HEIGHT))
            .align(Align2::LEFT_CENTER);
        ui.add(search);
        ui.add_space(SEARCH_GAP);
        let query = self.query.trim().to_lowercase();
        for tab in Tab::ALL {
            let selected = self.tab == tab && !self.searching();
            let dimmed =
                self.searching() && !GROUPS.iter().any(|g| g.tab == tab && g.matches(&query));
            if category_row(ui, tab.label(), selected, dimmed).clicked() {
                self.tab = tab;
                self.query.clear();
            }
        }
    }

    /// The groups to show: those the search finds across all tabs, else those of the selected tab.
    fn visible(&self) -> Vec<&'static Group> {
        let query = self.query.trim().to_lowercase();
        let wanted = |g: &&Group| {
            if self.searching() {
                g.matches(&query)
            } else {
                g.tab == self.tab
            }
        };
        GROUPS.into_iter().filter(wanted).collect()
    }

    fn page(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let spacing = ui.spacing_mut();
        spacing.item_spacing = vec2(8.0, ROW_GAP);
        spacing.interact_size.y = CONTROL_HEIGHT;
        spacing.icon_spacing = 6.0;
        if !self.searching() {
            title(ui, self.tab.label());
        }
        let groups = self.visible();
        if groups.is_empty() {
            let none = RichText::new(t("settings.none")).color(ui.visuals().weak_text_color());
            ui.vertical_centered(|ui| ui.label(none));
            return;
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - SCROLL_BAR_ROOM);
            self.groups(ui, &groups, actions);
        });
    }

    fn groups(&mut self, ui: &mut Ui, groups: &[&Group], actions: &mut Vec<Action>) {
        let searching = self.searching();
        let mut form = Form {
            settings: &mut self.draft,
            typed: &mut self.typed,
            actions,
            global_hotkeys: self.global_hotkeys,
            recording: &self.recording,
            preview: &mut self.preview,
        };
        for group in groups {
            let heading = heading(group, searching);
            group_box(ui, &heading, |ui| (group.show)(ui, &mut form));
        }
    }

    /// Esc empties the search before anything else.
    fn handle_escape(&mut self, ui: &Ui) {
        if self.searching() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.query.clear();
        }
    }
}

/// The group box title; in search results it reads "Tab › Group".
fn heading(group: &Group, searching: bool) -> String {
    if !searching {
        return t(group.title).to_owned();
    }
    let names = [("category", group.tab.label()), ("group", t(group.title))];
    tr("settings.search_group", &names)
}

/// The footer: the primary Close button, right-aligned. Every change is already applied.
fn footer(ui: &mut Ui, actions: &mut Vec<Action>) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let text = RichText::new(t("button.close")).color(theme::on_accent(ui.visuals()));
        let close = Button::new(text)
            .fill(ui.visuals().selection.stroke.color)
            .min_size(vec2(BUTTON_MIN_WIDTH, CONTROL_HEIGHT));
        if ui.add(close).clicked() {
            actions.push(Action::CloseSettings);
        }
    });
}

#[cfg(test)]
mod tests;
