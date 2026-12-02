//! The image shown on the canvas, uploaded as textures only when the editor or its revision changes.

use crate::views::tiles::{self, Tile};
use egui::{Context, TextureFilter, TextureOptions};
use ferroshot_app::editor::Editor;
use ferroshot_core::geometry::Rect as PixelRect;
use image::RgbaImage;
use std::borrow::Cow;

const OPTIONS: TextureOptions = TextureOptions {
    magnification: TextureFilter::Nearest,
    minification: TextureFilter::Linear,
    ..TextureOptions::LINEAR
};

struct Cached {
    editor: u64,
    revision: u64,
    tiles: Vec<Tile>,
}

#[derive(Default)]
pub struct TextureCache {
    cached: Option<Cached>,
}

impl TextureCache {
    /// The tiles of the rendered document. A new editor starts at the same revision as the one before,
    /// so the revision alone cannot tell them apart.
    pub fn tiles(&mut self, ctx: &Context, editor: &Editor) -> &[Tile] {
        let stale = self
            .cached
            .as_ref()
            .is_none_or(|c| (c.editor, c.revision) != (editor.id(), editor.revision()));
        if stale {
            self.cached = Some(Cached {
                editor: editor.id(),
                revision: editor.revision(),
                tiles: upload(ctx, &rendered(editor)),
            });
        }
        self.cached.as_ref().map_or(&[], |c| &c.tiles)
    }

    #[cfg(test)]
    pub fn first_id(&self) -> Option<egui::TextureId> {
        self.cached.as_ref()?.tiles.first().map(Tile::texture_id)
    }
}

fn rendered(editor: &Editor) -> Cow<'_, RgbaImage> {
    if editor.document().shapes.is_empty() {
        return Cow::Borrowed(editor.base());
    }
    Cow::Owned(editor.document().render(editor.base()))
}

fn upload(ctx: &Context, image: &RgbaImage) -> Vec<Tile> {
    let whole = PixelRect::new(0, 0, image.width(), image.height());
    tiles::upload(ctx, "editor-image", image, &whole, OPTIONS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn editor(color: [u8; 4]) -> Editor {
        Editor::new(RgbaImage::from_pixel(20, 10, Rgba(color)))
    }

    #[test]
    fn the_same_editor_and_revision_keep_their_texture() {
        let (ctx, mut cache) = (Context::default(), TextureCache::default());
        let editor = editor([1, 2, 3, 255]);
        let first = cache.tiles(&ctx, &editor)[0].texture_id();
        assert_eq!(cache.tiles(&ctx, &editor)[0].texture_id(), first);
    }

    #[test]
    fn a_second_unedited_editor_shows_its_own_pixels() {
        let (ctx, mut cache) = (Context::default(), TextureCache::default());
        let (first, second) = (editor([1, 2, 3, 255]), editor([9, 8, 7, 255]));
        assert_eq!(first.revision(), second.revision());
        let before = cache.tiles(&ctx, &first)[0].texture_id();
        let after = cache.tiles(&ctx, &second)[0].texture_id();
        assert_ne!(before, after);
    }
}
