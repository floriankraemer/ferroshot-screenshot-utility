//! Geometry helpers on [`Shape`]: bounds and translation.

use super::{Point2, Shape, text};
use crate::geometry::Rect;

pub const MARKER_RADIUS: f32 = 14.0;

/// Arrow head length for a stroke width.
pub fn arrow_head_len(width: f32) -> f32 {
    (width * 4.0).max(12.0)
}

/// Smallest pixel rectangle covering the shape including its stroke.
pub fn bounds(shape: &Shape) -> Rect {
    match shape {
        Shape::Pen { points, stroke } | Shape::Highlighter { points, stroke } => {
            around_points(points, stroke.width / 2.0)
        }
        Shape::Line { from, to, stroke } => around_points(&[*from, *to], stroke.width / 2.0),
        Shape::Arrow { from, to, stroke } => around_points(
            &[*from, *to],
            stroke.width / 2.0 + arrow_head_len(stroke.width),
        ),
        Shape::Rect { rect, stroke, .. } | Shape::Ellipse { rect, stroke, .. } => {
            grow(*rect, (stroke.width / 2.0).ceil() as i32)
        }
        Shape::Text {
            pos, text, size, ..
        } => {
            let (w, h) = text::measure(text, *size);
            around_points(
                &[
                    *pos,
                    Point2 {
                        x: pos.x + w,
                        y: pos.y + h,
                    },
                ],
                0.0,
            )
        }
        Shape::Marker { pos, .. } => around_points(&[*pos], MARKER_RADIUS),
        Shape::Blur { rect } | Shape::Pixelate { rect } => *rect,
    }
}

/// Moves the shape by `(dx, dy)` pixels; rectangles snap to whole pixels.
pub fn translate(shape: &mut Shape, dx: f32, dy: f32) {
    let shift = |p: &mut Point2| {
        p.x += dx;
        p.y += dy;
    };
    match shape {
        Shape::Pen { points, .. } | Shape::Highlighter { points, .. } => {
            points.iter_mut().for_each(shift)
        }
        Shape::Line { from, to, .. } | Shape::Arrow { from, to, .. } => {
            shift(from);
            shift(to);
        }
        Shape::Text { pos, .. } | Shape::Marker { pos, .. } => shift(pos),
        Shape::Rect { rect, .. }
        | Shape::Ellipse { rect, .. }
        | Shape::Blur { rect }
        | Shape::Pixelate { rect } => {
            rect.x = (rect.x as f32 + dx).round() as i32;
            rect.y = (rect.y as f32 + dy).round() as i32;
        }
    }
}

fn grow(rect: Rect, by: i32) -> Rect {
    Rect::new(
        rect.x - by,
        rect.y - by,
        rect.w + 2 * by as u32,
        rect.h + 2 * by as u32,
    )
}

fn around_points(points: &[Point2], margin: f32) -> Rect {
    let fold = |(lo, hi): ((f32, f32), (f32, f32)), p: &Point2| {
        (
            (lo.0.min(p.x), lo.1.min(p.y)),
            (hi.0.max(p.x), hi.1.max(p.y)),
        )
    };
    let start = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    let ((x0, y0), (x1, y1)) = points.iter().fold(start, fold);
    if x0 > x1 {
        return Rect::default();
    }
    let (left, top) = ((x0 - margin).floor(), (y0 - margin).floor());
    let (right, bottom) = ((x1 + margin).ceil(), (y1 + margin).ceil());
    Rect::new(
        left as i32,
        top as i32,
        (right - left) as u32,
        (bottom - top) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::Stroke;

    fn stroke(width: f32) -> Stroke {
        Stroke {
            color: [0, 0, 0, 255],
            width,
        }
    }

    #[test]
    fn line_bounds_include_half_the_stroke() {
        let line = Shape::Line {
            from: Point2 { x: 10.0, y: 10.0 },
            to: Point2 { x: 20.0, y: 14.0 },
            stroke: stroke(4.0),
        };
        assert_eq!(bounds(&line), Rect::new(8, 8, 14, 8));
    }

    #[test]
    fn empty_pen_has_empty_bounds() {
        let pen = Shape::Pen {
            points: vec![],
            stroke: stroke(2.0),
        };
        assert!(bounds(&pen).is_empty());
    }

    #[test]
    fn translate_moves_every_variant_point() {
        let mut rect = Shape::Rect {
            rect: Rect::new(1, 2, 3, 4),
            stroke: stroke(1.0),
            fill: None,
        };
        translate(&mut rect, 5.0, -2.0);
        assert!(matches!(rect, Shape::Rect { rect, .. } if rect == Rect::new(6, 0, 3, 4)));
        let mut pen = Shape::Pen {
            points: vec![Point2 { x: 1.0, y: 1.0 }],
            stroke: stroke(1.0),
        };
        translate(&mut pen, 1.5, 0.5);
        assert!(matches!(pen, Shape::Pen { points, .. } if points[0] == Point2 { x: 2.5, y: 1.5 }));
    }
}
