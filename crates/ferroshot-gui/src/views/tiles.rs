//! Images larger than the GPU texture limit are uploaded as tiles.

use egui::{Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions, pos2};
use ferroshot_core::geometry::Rect as PixelRect;
use image::{RgbaImage, imageops};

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
    /// In pixels of the uploaded image.
    pub area: PixelRect,
    handle: TextureHandle,
}

impl Tile {
    #[cfg(test)]
    pub fn texture_id(&self) -> egui::TextureId {
        self.handle.id()
    }

    pub fn paint(&self, painter: &Painter, screen: Rect) {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(self.handle.id(), screen, uv, Color32::WHITE);
    }
}

/// Uploads `region` of `image` as textures within the limit of the GPU. `region` must lie inside `image`.
pub fn upload(
    ctx: &Context,
    name: &str,
    image: &RgbaImage,
    region: &PixelRect,
    options: TextureOptions,
) -> Vec<Tile> {
    let max_side = ctx.input(|i| i.max_texture_side) as u32;
    tile_areas(region.w, region.h, max_side)
        .into_iter()
        .map(|part| {
            let area = PixelRect::new(region.x + part.x, region.y + part.y, part.w, part.h);
            Tile {
                handle: ctx.load_texture(name, color_image(image, &area), options),
                area,
            }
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
    use image::Rgba;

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

    #[test]
    fn a_region_is_tiled_in_image_coordinates() {
        let ctx = Context::default();
        let image = RgbaImage::from_pixel(300, 100, Rgba([1, 2, 3, 255]));
        let region = PixelRect::new(100, 20, 200, 60);
        let tiles = upload(&ctx, "test", &image, &region, TextureOptions::NEAREST);
        let covered: u64 = tiles
            .iter()
            .map(|t| u64::from(t.area.w) * u64::from(t.area.h))
            .sum();
        assert_eq!(covered, 200 * 60);
        assert!(
            tiles
                .iter()
                .all(|t| region.intersect(&t.area).as_ref() == Some(&t.area))
        );
    }
}
