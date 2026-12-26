//! The export dialog of a layer recording: style the effects, watch the preview, write the new video.

use super::CONTENT_PADDING;
use super::effects_preview::EffectsPreview;
use super::settings::style;
use crate::action::{Action, ExportAction};
use crate::theme;
use egui::{
    Align, Button, CentralPanel, Context, Frame, Layout, Margin, Panel, ProgressBar, RichText,
    ScrollArea, Ui, ViewportBuilder, ViewportId,
};
use ferroshot_app::i18n::t;
use ferroshot_core::settings::recording::RecordingSettings;
use std::path::PathBuf;

const WINDOW_SIZE: [f32; 2] = [560.0, 640.0];
const MIN_WINDOW_SIZE: [f32; 2] = [480.0, 420.0];

pub struct ExportView {
    pub video: PathBuf,
    pub project: PathBuf,
    /// The style of this export; changing it leaves the settings alone.
    pub style: RecordingSettings,
    /// Only ever set by the user.
    pub delete_project: bool,
    preview: EffectsPreview,
}

impl ExportView {
    pub fn new(video: PathBuf, project: PathBuf, style: RecordingSettings) -> Self {
        Self {
            video,
            project,
            style,
            delete_project: false,
            preview: EffectsPreview::default(),
        }
    }

    /// The window as its own native window. `progress` is set while an export runs.
    pub fn show(&mut self, ctx: &Context, progress: Option<f32>) -> Vec<Action> {
        let builder = ViewportBuilder::default()
            .with_title(t("record.export.title"))
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size(MIN_WINDOW_SIZE);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("export"), builder, |ui, _| {
            let mut actions = self.content(ui, progress);
            if ui.input(|input| input.viewport().close_requested()) {
                actions.push(Action::Export(ExportAction::Close));
            }
            actions
        })
    }

    pub fn content(&mut self, ui: &mut Ui, progress: Option<f32>) -> Vec<Action> {
        let mut actions = Vec::new();
        let style = ui.style().clone();
        let margin = Margin::same(CONTENT_PADDING);
        Panel::bottom("export-footer")
            .frame(Frame::side_top_panel(&style).inner_margin(margin))
            .show(ui, |ui| self.footer(ui, progress, &mut actions));
        CentralPanel::default()
            .frame(Frame::central_panel(&style).inner_margin(margin))
            .show(ui, |ui| self.body(ui, progress.is_none()));
        actions
    }

    fn body(&mut self, ui: &mut Ui, editable: bool) {
        style::page_metrics(ui);
        ui.label(t("record.export.hint"));
        self.preview.show(ui, self.style.cursor, self.style.keys);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_enabled_ui(editable, |ui| {
                style::cursor_rows(ui, &mut self.style.cursor, true);
                ui.weak(t("record.export.sound_fixed"));
                ui.separator();
                style::show_keys(ui, &mut self.style.keys, true);
                style::key_rows(ui, &mut self.style.keys);
            });
        });
    }

    fn footer(&mut self, ui: &mut Ui, progress: Option<f32>, actions: &mut Vec<Action>) {
        if let Some(done) = progress {
            ui.add(ProgressBar::new(done).show_percentage());
        }
        ui.add_enabled(
            progress.is_none(),
            egui::Checkbox::new(&mut self.delete_project, t("record.export.delete_project")),
        );
        // The row bounds the layout's height; on its own it keeps the height the progress bar gave.
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                buttons(ui, progress.is_none(), actions);
            });
        });
    }
}

fn buttons(ui: &mut Ui, ready: bool, actions: &mut Vec<Action>) {
    if ui.button(t("button.close")).clicked() {
        actions.push(Action::Export(ExportAction::Close));
    }
    let text = RichText::new(t("record.export.export")).color(theme::on_accent(ui.visuals()));
    let export = Button::new(text).fill(ui.visuals().selection.stroke.color);
    if ui.add_enabled(ready, export).clicked() {
        actions.push(Action::Export(ExportAction::Start));
    }
}

#[cfg(test)]
mod tests;
