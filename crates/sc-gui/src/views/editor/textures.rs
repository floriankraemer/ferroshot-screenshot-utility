//! The image shown on the canvas, uploaded as textures only when the editor revision changes.

use egui::{Color32, ColorImage, Context, TextureFilter, TextureHandle, TextureOptions, pos2};
use image::{RgbaImage, imageops};
use sc_app::editor::Editor;
use sc_core::geometry::Rect as PixelRect;
use std::borrow::Cow;

const OPTIONS: TextureOptions = TextureOptions {
    magnification: TextureFilter::Nearest,
    minification: TextureFilter::Linear,
    ..TextureOptions::LINEAR
};

/// Image areas of at most `max_side` pixels per side that together cover `width` x `height`.
pub fn tile_areas(width: u32, height: u32, max_side: u32) -> Vec<PixelRect> {
    let max_side = max_side.max(1);
    let spans = |len: u32| (0..len).step_by(max_side as usize).collect::<Vec<_>>();
    let mut tiles = Vec::new();
    for y in spans(height) {
        for x in spans(width) {
            let (w, h) = (max_side.min(width - x), max_side.min(height - y));
            tiles.push(PixelRect::new(x as i32, y as i32, w, h));
        }
    }
    tiles
}

pub struct Tile {
    pub area: PixelRect,
    handle: TextureHandle,
}

impl Tile {
    #[cfg(test)]
    pub fn texture_id(&self) -> egui::TextureId {
        self.handle.id()
    }

    pub fn paint(&self, painter: &egui::Painter, screen: egui::Rect) {
        let uv = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(self.handle.id(), screen, uv, Color32::WHITE);
    }
}

struct Cached {
    revision: u64,
    tiles: Vec<Tile>,
}

#[derive(Default)]
pub struct TextureCache {
    cached: Option<Cached>,
}

impl TextureCache {
    /// The tiles of the rendered document. One cache belongs to one editor.
    pub fn tiles(&mut self, ctx: &Context, editor: &Editor) -> &[Tile] {
        let stale = self
            .cached
            .as_ref()
            .is_none_or(|c| c.revision != editor.revision());
        if stale {
            self.cached = Some(Cached {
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
    let max_side = ctx.input(|i| i.max_texture_side) as u32;
    tile_areas(image.width(), image.height(), max_side)
        .into_iter()
        .map(|area| Tile {
            handle: ctx.load_texture("editor-image", color_image(image, &area), OPTIONS),
            area,
        })
        .collect()
}

fn color_image(image: &RgbaImage, area: &PixelRect) -> ColorImage {
    let size = [area.w as usize, area.h as usize];
    if (area.w, area.h) == image.dimensions() {
        return ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    }
    let part = imageops::crop_imm(image, area.x as u32, area.y as u32, area.w, area.h).to_image();
    ColorImage::from_rgba_unmultiplied(size, part.as_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_image_is_one_tile() {
        assert_eq!(
            tile_areas(100, 80, 8192),
            vec![PixelRect::new(0, 0, 100, 80)]
        );
    }

    #[test]
    fn a_wide_image_is_split_along_the_texture_limit() {
        assert_eq!(
            tile_areas(250, 50, 100),
            vec![
                PixelRect::new(0, 0, 100, 50),
                PixelRect::new(100, 0, 100, 50),
                PixelRect::new(200, 0, 50, 50),
            ]
        );
    }

    #[test]
    fn the_tiles_cover_the_image_exactly_once() {
        let tiles = tile_areas(301, 205, 128);
        let covered: u64 = tiles.iter().map(|t| u64::from(t.w) * u64::from(t.h)).sum();
        assert_eq!(covered, 301 * 205);
        assert_eq!(tiles.len(), 3 * 2);
    }
}
