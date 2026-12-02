//! The image shown on the canvas, uploaded as textures only when the editor or its revision changes.

use crate::views::tiles::{self, Tile};
use egui::{Context, TextureFilter, TextureOptions};
use ferroshot_app::editor::Editor;
use ferroshot_core::geometry::Rect as PixelRect;
use image::RgbaImage;
use std::borrow::Cow;

/// Below this many screen pixels per image pixel the image is smoothed so anti-aliased edges stay soft.
/// Beyond it single pixels are the point of zooming, so they stay sharp squares.
const SHARP_FROM_SCALE: f32 = 3.0;

fn options(smooth: bool) -> TextureOptions {
    let magnification = if smooth {
        TextureFilter::Linear
    } else {
        TextureFilter::Nearest
    };
    TextureOptions {
        magnification,
        ..TextureOptions::LINEAR
    }
}

struct Cached {
    editor: u64,
    revision: u64,
    smooth: bool,
    tiles: Vec<Tile>,
}

#[derive(Default)]
pub struct TextureCache {
    cached: Option<Cached>,
}

impl TextureCache {
    /// The tiles of the rendered document. A new editor starts at the same revision as the one before,
    /// so the revision alone cannot tell them apart.
    pub fn tiles(&mut self, ctx: &Context, editor: &Editor, zoom: f32) -> &[Tile] {
        let smooth = zoom * ctx.pixels_per_point() < SHARP_FROM_SCALE;
        let stale = self.cached.as_ref().is_none_or(|c| {
            (c.editor, c.revision, c.smooth) != (editor.id(), editor.revision(), smooth)
        });
        if stale {
            self.cached = Some(Cached {
                editor: editor.id(),
                revision: editor.revision(),
                smooth,
                tiles: upload(ctx, &rendered(editor), smooth),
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

fn upload(ctx: &Context, image: &RgbaImage, smooth: bool) -> Vec<Tile> {
    let whole = PixelRect::new(0, 0, image.width(), image.height());
    tiles::upload(ctx, "editor-image", image, &whole, options(smooth))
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
        let first = cache.tiles(&ctx, &editor, 1.0)[0].texture_id();
        assert_eq!(cache.tiles(&ctx, &editor, 1.0)[0].texture_id(), first);
    }

    #[test]
    fn a_second_unedited_editor_shows_its_own_pixels() {
        let (ctx, mut cache) = (Context::default(), TextureCache::default());
        let (first, second) = (editor([1, 2, 3, 255]), editor([9, 8, 7, 255]));
        assert_eq!(first.revision(), second.revision());
        let before = cache.tiles(&ctx, &first, 1.0)[0].texture_id();
        let after = cache.tiles(&ctx, &second, 1.0)[0].texture_id();
        assert_ne!(before, after);
    }
}
