//! Editing operations on [`Document`]: add, remove, move, pick, undo, crop and render.

use super::hit::topmost;
use super::shapes::{bounds, translate};
use super::{Document, Point2, Shape, render};
use crate::geometry::Rect;
use image::RgbaImage;

/// Pixels around a point that still count as hitting a shape.
pub const HIT_TOLERANCE: f32 = 4.0;

impl Document {
    pub fn add(&mut self, shape: Shape) {
        self.history.record(&self.shapes);
        self.shapes.push(shape);
    }

    /// Removes and returns the shape at `index`.
    pub fn remove(&mut self, index: usize) -> Option<Shape> {
        if index >= self.shapes.len() {
            return None;
        }
        self.history.record(&self.shapes);
        Some(self.shapes.remove(index))
    }

    /// Translates the shape at `index` as one undoable edit; `false` when there is no such shape.
    pub fn move_shape(&mut self, index: usize, dx: f32, dy: f32) -> bool {
        if index >= self.shapes.len() {
            return false;
        }
        self.history.record(&self.shapes);
        translate(&mut self.shapes[index], dx, dy);
        true
    }

    /// Index of the topmost shape under `pt`.
    pub fn hit_test(&self, pt: Point2) -> Option<usize> {
        self.hit_test_with_tolerance(pt, HIT_TOLERANCE)
    }

    pub fn hit_test_with_tolerance(&self, pt: Point2, tolerance: f32) -> Option<usize> {
        topmost(&self.shapes, pt, tolerance)
    }

    /// Number for the next marker: one above the highest in use, so numbers never repeat.
    pub fn next_marker_number(&self) -> u32 {
        let highest = self.shapes.iter().filter_map(|s| match s {
            Shape::Marker { n, .. } => Some(*n),
            _ => None,
        });
        highest.max().map_or(1, |n| n.saturating_add(1))
    }

    pub fn undo(&mut self) -> bool {
        self.history.undo(&mut self.shapes)
    }

    pub fn redo(&mut self) -> bool {
        self.history.redo(&mut self.shapes)
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Paints every shape onto a copy of `base`.
    pub fn render(&self, base: &RgbaImage) -> RgbaImage {
        render::render(&self.shapes, base)
    }

    /// Moves the shapes into the coordinates of the image cropped to `rect` and drops shapes
    /// left entirely outside. The base image changes size, so undo history is cleared.
    pub fn crop(&mut self, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        self.shapes.retain(|s| bounds(s).intersect(&rect).is_some());
        let (dx, dy) = (-(rect.x as f32), -(rect.y as f32));
        self.shapes.iter_mut().for_each(|s| translate(s, dx, dy));
        self.history.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::Stroke;
    use image::Rgba;

    const RED: [u8; 4] = [255, 0, 0, 255];

    fn filled(rect: Rect, color: [u8; 4]) -> Shape {
        Shape::Rect {
            rect,
            stroke: Stroke { color, width: 1.0 },
            fill: Some(color),
        }
    }

    fn marker(n: u32) -> Shape {
        Shape::Marker {
            n,
            pos: Point2::default(),
            color: RED,
        }
    }

    fn white(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]))
    }

    #[test]
    fn undo_and_redo_walk_the_history() {
        let mut doc = Document::default();
        doc.add(marker(1));
        doc.add(marker(2));
        assert!(doc.undo());
        assert_eq!(doc.shapes, vec![marker(1)]);
        assert!(doc.redo());
        assert_eq!(doc.shapes.len(), 2);
        doc.undo();
        doc.add(marker(3));
        assert!(!doc.redo());
        assert!(!Document::default().undo());
    }

    #[test]
    fn remove_and_move_are_undoable_and_validate_the_index() {
        let mut doc = Document::default();
        doc.add(filled(Rect::new(0, 0, 4, 4), RED));
        assert!(doc.move_shape(0, 3.0, 2.0));
        assert!(!doc.move_shape(5, 1.0, 1.0));
        assert!(
            matches!(&doc.shapes[0], Shape::Rect { rect, .. } if *rect == Rect::new(3, 2, 4, 4))
        );
        doc.undo();
        assert!(matches!(&doc.shapes[0], Shape::Rect { rect, .. } if rect.x == 0));
        assert!(doc.remove(3).is_none());
        assert!(doc.remove(0).is_some());
        doc.undo();
        assert_eq!(doc.shapes.len(), 1);
    }

    #[test]
    fn marker_numbers_continue_after_the_highest() {
        let mut doc = Document::default();
        assert_eq!(doc.next_marker_number(), 1);
        doc.add(marker(1));
        doc.add(marker(7));
        doc.remove(1);
        assert_eq!(doc.next_marker_number(), 2);
    }

    #[test]
    fn hit_test_returns_the_topmost_shape() {
        let mut doc = Document::default();
        doc.add(filled(Rect::new(0, 0, 20, 20), RED));
        doc.add(filled(Rect::new(10, 10, 20, 20), RED));
        assert_eq!(doc.hit_test(Point2 { x: 15.0, y: 15.0 }), Some(1));
        assert_eq!(doc.hit_test(Point2 { x: 2.0, y: 2.0 }), Some(0));
        assert_eq!(doc.hit_test(Point2 { x: 90.0, y: 90.0 }), None);
    }

    #[test]
    fn crop_translates_keeps_overlapping_and_drops_outside() {
        let mut doc = Document::default();
        doc.add(filled(Rect::new(10, 10, 5, 5), RED));
        doc.add(filled(Rect::new(40, 40, 5, 5), RED));
        doc.add(Shape::Line {
            from: Point2 { x: 8.0, y: 12.0 },
            to: Point2 { x: 14.0, y: 12.0 },
            stroke: Stroke {
                color: RED,
                width: 2.0,
            },
        });
        doc.crop(Rect::new(10, 10, 20, 20));
        assert_eq!(doc.shapes.len(), 2);
        assert!(
            matches!(&doc.shapes[0], Shape::Rect { rect, .. } if *rect == Rect::new(0, 0, 5, 5))
        );
        assert!(
            matches!(&doc.shapes[1], Shape::Line { from, .. } if *from == Point2 { x: -2.0, y: 2.0 })
        );
        assert!(!doc.can_undo());
    }

    #[test]
    fn crop_then_render_matches_render_then_crop() {
        let mut doc = Document::default();
        doc.add(filled(Rect::new(12, 12, 6, 6), RED));
        let full = doc.render(&white(30, 30));
        let expected = image::imageops::crop_imm(&full, 10, 10, 10, 10).to_image();
        doc.crop(Rect::new(10, 10, 10, 10));
        assert_eq!(doc.render(&white(10, 10)), expected);
    }

    #[test]
    fn render_fills_rect_pixels_and_leaves_the_rest() {
        let mut doc = Document::default();
        doc.add(filled(Rect::new(2, 2, 4, 4), RED));
        let out = doc.render(&white(10, 10));
        assert_eq!(out.get_pixel(3, 3).0, RED);
        assert_eq!(out.get_pixel(8, 8).0, [255; 4]);
    }

    #[test]
    fn render_blends_translucent_fill_and_anti_aliases_edges() {
        let mut doc = Document::default();
        doc.add(Shape::Ellipse {
            rect: Rect::new(0, 0, 20, 20),
            stroke: Stroke {
                color: [0, 0, 255, 255],
                width: 1.0,
            },
            fill: Some([255, 0, 0, 128]),
        });
        let out = doc.render(&white(20, 20));
        let centre = out.get_pixel(10, 10).0;
        assert!(centre[0] > 240 && (100..160).contains(&centre[1]) && centre[3] == 255);
        let edge = out.get_pixel(1, 4).0;
        assert!(edge != [255; 4] && edge != [0, 0, 255, 255]);
    }

    #[test]
    fn highlighter_multiplies_and_keeps_dark_content() {
        let mut base = white(20, 10);
        base.put_pixel(10, 5, Rgba([0, 0, 0, 255]));
        let mut doc = Document::default();
        doc.add(Shape::Highlighter {
            points: vec![Point2 { x: 0.0, y: 5.0 }, Point2 { x: 20.0, y: 5.0 }],
            stroke: Stroke {
                color: [255, 255, 0, 255],
                width: 6.0,
            },
        });
        let out = doc.render(&base);
        assert_eq!(out.get_pixel(3, 5).0, [255, 255, 0, 255]);
        assert_eq!(out.get_pixel(10, 5).0, [0, 0, 0, 255]);
    }

    #[test]
    fn pen_line_and_arrow_draw_pixels() {
        let stroke = Stroke {
            color: [0, 0, 0, 255],
            width: 3.0,
        };
        let mut doc = Document::default();
        doc.add(Shape::Pen {
            points: vec![Point2 { x: 2.0, y: 2.0 }, Point2 { x: 2.0, y: 20.0 }],
            stroke,
        });
        doc.add(Shape::Line {
            from: Point2 { x: 5.0, y: 10.0 },
            to: Point2 { x: 20.0, y: 10.0 },
            stroke,
        });
        doc.add(Shape::Arrow {
            from: Point2 { x: 5.0, y: 28.0 },
            to: Point2 { x: 38.0, y: 28.0 },
            stroke,
        });
        let out = doc.render(&white(40, 40));
        assert_eq!(out.get_pixel(2, 10).0[0], 0);
        assert_eq!(out.get_pixel(12, 10).0[0], 0);
        assert_eq!(out.get_pixel(15, 28).0[0], 0);
        assert!(
            out.get_pixel(30, 25).0[0] < 100,
            "arrow head is wider than the shaft"
        );
    }

    #[test]
    fn text_and_marker_paint_inside_their_bounds_only() {
        let mut doc = Document::default();
        doc.add(Shape::Text {
            pos: Point2 { x: 4.0, y: 4.0 },
            text: "Hi".into(),
            size: 24.0,
            color: [0, 0, 0, 255],
        });
        doc.add(Shape::Marker {
            n: 3,
            pos: Point2 { x: 80.0, y: 80.0 },
            color: RED,
        });
        let out = doc.render(&white(100, 100));
        assert!(out.pixels().any(|p| p.0[0] < 100 && p.0[1] < 100));
        assert_eq!(out.get_pixel(80, 66).0, RED);
        assert_eq!(out.get_pixel(60, 95).0, [255; 4]);
        assert!(
            (70..90).any(|x| (70..90).any(|y| out.get_pixel(x, y).0[1] > 200
                && out.get_pixel(x, y).0[0] > 200
                && out.get_pixel(x, y).0[2] > 200
                && (x as i32 - 80).abs() < 8))
        );
    }

    #[test]
    fn blur_and_pixelate_shapes_alter_the_base() {
        let base = RgbaImage::from_fn(30, 30, |x, y| {
            let v = 255 * ((x + y) % 2) as u8;
            Rgba([v, v, v, 255])
        });
        let mut doc = Document::default();
        doc.add(Shape::Blur {
            rect: Rect::new(0, 0, 15, 30),
        });
        doc.add(Shape::Pixelate {
            rect: Rect::new(15, 0, 15, 30),
        });
        let out = doc.render(&base);
        assert_ne!(out.get_pixel(7, 15), base.get_pixel(7, 15));
        assert_eq!(out.get_pixel(16, 1), out.get_pixel(17, 2));
    }

    #[test]
    fn render_of_an_empty_image_is_a_no_op() {
        let mut doc = Document::default();
        doc.add(marker(1));
        assert_eq!(doc.render(&RgbaImage::new(0, 0)).dimensions(), (0, 0));
    }
}
