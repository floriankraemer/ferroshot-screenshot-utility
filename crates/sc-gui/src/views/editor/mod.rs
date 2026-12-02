//! The annotation editor view: tool bar, zoomable canvas, live preview of the tool gestures.
//! All state that matters lives in `sc_app::editor::Editor`; this module maps pointer, keyboard
//! and wheel input onto it and draws the result.

mod canvas;
mod crop;
mod icons;
mod paint;
mod text_entry;
mod textures;
mod toolbar;
mod viewport;

use super::CONTENT_PADDING;
use crate::action::Action;
use egui::{Frame, Margin, Pos2, Rect, Ui, Vec2};
use icons::Icons;
use sc_app::editor::Editor;
use sc_app::region::RegionSelector;
use text_entry::TextEntry;
use textures::TextureCache;
use viewport::{Projection, View};

/// View-only state of one editor. Create a new one whenever the `Editor` is replaced: the texture
/// cache is keyed by the editor's revision, not by its identity.
pub struct EditorViewState {
    view: View,
    textures: TextureCache,
    icons: Icons,
    text: Option<TextEntry>,
    crop: Option<RegionSelector>,
    projection: Projection,
    canvas_size: Vec2,
}

impl EditorViewState {
    pub fn new() -> Self {
        Self {
            view: View::default(),
            textures: TextureCache::default(),
            icons: Icons::load(),
            text: None,
            crop: None,
            projection: Projection {
                origin: Pos2::ZERO,
                zoom: 1.0,
            },
            canvas_size: Vec2::ZERO,
        }
    }

    fn remember(&mut self, projection: Projection, canvas_size: Vec2) {
        self.projection = projection;
        self.canvas_size = canvas_size;
    }

    fn canvas_size(&self) -> Vec2 {
        self.canvas_size
    }

    fn image_area(&self, proj: &Projection, editor: &Editor) -> Rect {
        let (w, h) = editor.base().dimensions();
        proj.rect_to_screen(&sc_core::geometry::Rect::new(0, 0, w, h))
    }

    #[cfg(test)]
    fn first_texture_id(&self) -> Option<egui::TextureId> {
        self.textures.first_id()
    }

    #[cfg(test)]
    fn screen_of(&self, x: f32, y: f32) -> Pos2 {
        self.projection
            .to_screen(sc_core::annotate::Point2 { x, y })
    }
}

impl Default for EditorViewState {
    fn default() -> Self {
        Self::new()
    }
}

/// Draws the editor into `ui` and returns what the user asked the app to do.
pub fn show(ui: &mut Ui, editor: &mut Editor, state: &mut EditorViewState) -> Vec<Action> {
    Frame::NONE
        .inner_margin(Margin::same(CONTENT_PADDING))
        .show(ui, |ui| {
            let actions = toolbar::show(ui, editor, state);
            canvas::show(ui, editor, state);
            actions
        })
        .inner
}

#[cfg(test)]
mod tests;
