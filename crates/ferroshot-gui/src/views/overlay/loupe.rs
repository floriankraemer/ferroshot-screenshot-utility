//! The magnifier next to the pointer: enlarged pixels, a crosshair on the pixel under the pointer,
//! its color and position.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};
use ferroshot_app::i18n::tr;
use ferroshot_app::region::RegionSelector;
use ferroshot_core::capture::Capture;
use ferroshot_core::geometry::Point;

/// Source pixels per side; odd so the pointer pixel is the center cell.
const SIDE: u32 = 15;
const CELL: f32 = 8.0;
const FOOTER: f32 = 44.0;
const GAP: f32 = 24.0;
const BACKDROP: Color32 = Color32::from_black_alpha(220);

pub fn panel_size() -> Vec2 {
    let grid = SIDE as f32 * CELL;
    vec2(grid, grid + FOOTER)
}

/// Top-left corner of the panel: diagonally below the pointer, flipped where it would leave `bounds`.
pub fn panel_origin(pointer: Pos2, size: Vec2, bounds: Rect) -> Pos2 {
    let flip = |p: f32, extent: f32, max: f32| {
        if p + GAP + extent <= max {
            p + GAP
        } else {
            p - GAP - extent
        }
    };
    pos2(
        flip(pointer.x, size.x, bounds.max.x).max(bounds.min.x),
        flip(pointer.y, size.y, bounds.max.y).max(bounds.min.y),
    )
}

pub fn hex(rgba: [u8; 4]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgba[0], rgba[1], rgba[2])
}

fn pixel_at(capture: &Capture, p: Point) -> Option<[u8; 4]> {
    let x = u32::try_from(i64::from(p.x) - i64::from(capture.origin.x)).ok()?;
    let y = u32::try_from(i64::from(p.y) - i64::from(capture.origin.y)).ok()?;
    capture.image.get_pixel_checked(x, y).map(|p| p.0)
}

pub struct Loupe<'a> {
    pub capture: &'a Capture,
    pub selector: &'a RegionSelector,
    pub bounds: Rect,
}

impl Loupe<'_> {
    pub fn paint(&self, painter: &Painter, pointer_at: Pos2, cursor: Point) {
        let size = panel_size();
        let origin = panel_origin(pointer_at, size, self.bounds);
        let panel = Rect::from_min_size(origin, size);
        painter.rect_filled(panel, 4.0, BACKDROP);
        let source = self.selector.magnifier_source(cursor, SIDE);
        self.pixels(painter, origin, &source);
        self.crosshair(painter, origin, cursor, source.x, source.y);
        self.footer(painter, panel, cursor);
    }

    fn pixels(&self, painter: &Painter, origin: Pos2, source: &ferroshot_core::geometry::Rect) {
        let cells = (0..source.h).flat_map(|row| (0..source.w).map(move |col| (col, row)));
        for (col, row) in cells {
            let at = Point {
                x: source.x + col as i32,
                y: source.y + row as i32,
            };
            let Some(rgba) = pixel_at(self.capture, at) else {
                continue;
            };
            let min = origin + vec2(col as f32, row as f32) * CELL;
            let cell = Rect::from_min_size(min, Vec2::splat(CELL));
            painter.rect_filled(cell, 0.0, Color32::from_rgb(rgba[0], rgba[1], rgba[2]));
        }
    }

    fn crosshair(&self, painter: &Painter, origin: Pos2, cursor: Point, left: i32, top: i32) {
        let center = vec2((cursor.x - left) as f32, (cursor.y - top) as f32) * CELL;
        let cell = Rect::from_min_size(origin + center, Vec2::splat(CELL));
        let grid = Rect::from_min_size(origin, Vec2::splat(SIDE as f32 * CELL));
        let stroke = Stroke::new(1.0, Color32::WHITE);
        painter.line_segment(
            [
                pos2(grid.min.x, cell.center().y),
                pos2(grid.max.x, cell.center().y),
            ],
            stroke,
        );
        painter.line_segment(
            [
                pos2(cell.center().x, grid.min.y),
                pos2(cell.center().x, grid.max.y),
            ],
            stroke,
        );
        painter.rect_stroke(
            cell,
            0.0,
            Stroke::new(1.5, Color32::BLACK),
            StrokeKind::Outside,
        );
    }

    fn footer(&self, painter: &Painter, panel: Rect, cursor: Point) {
        let font = FontId::monospace(12.0);
        let (x, y) = (cursor.x.to_string(), cursor.y.to_string());
        let place = tr("region.position", &[("x", &x), ("y", &y)]);
        let line = |row: f32| pos2(panel.center().x, panel.max.y - FOOTER + 8.0 + row * 16.0);
        painter.text(
            line(0.0),
            Align2::CENTER_TOP,
            place,
            font.clone(),
            Color32::WHITE,
        );
        let Some(rgba) = pixel_at(self.capture, cursor) else {
            return;
        };
        painter.text(
            line(1.0),
            Align2::CENTER_TOP,
            hex(rgba),
            font,
            Color32::WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroshot_core::geometry::Rect as PixelRect;
    use image::{Rgba, RgbaImage};

    const BOUNDS: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 700.0));

    #[test]
    fn the_panel_sits_below_and_right_of_the_pointer() {
        let origin = panel_origin(pos2(100.0, 100.0), panel_size(), BOUNDS);
        assert_eq!(origin, pos2(124.0, 124.0));
    }

    #[test]
    fn the_panel_flips_to_stay_inside_the_window() {
        let size = panel_size();
        let origin = panel_origin(pos2(990.0, 690.0), size, BOUNDS);
        assert_eq!(origin, pos2(990.0 - 24.0 - size.x, 690.0 - 24.0 - size.y));
    }

    #[test]
    fn colors_are_shown_as_upper_case_hex() {
        assert_eq!(hex([255, 0, 171, 255]), "#FF00AB");
    }

    #[test]
    fn pixels_are_read_relative_to_the_capture_origin() {
        let mut image = RgbaImage::new(10, 10);
        image.put_pixel(2, 3, Rgba([9, 8, 7, 255]));
        let capture = Capture {
            image,
            origin: PixelRect::new(-100, 50, 10, 10),
            monitors: Vec::new(),
            title: None,
        };
        assert_eq!(
            pixel_at(&capture, Point { x: -98, y: 53 }),
            Some([9, 8, 7, 255])
        );
        assert_eq!(pixel_at(&capture, Point { x: -101, y: 53 }), None);
        assert_eq!(pixel_at(&capture, Point { x: -90, y: 53 }), None);
    }
}
