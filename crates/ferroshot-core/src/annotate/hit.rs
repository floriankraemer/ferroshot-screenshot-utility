//! Picking: which shape lies under a point.

use super::shapes::{MARKER_RADIUS, bounds};
use super::{Point2, Shape};
use crate::geometry::Rect;

/// Index of the topmost shape within `tolerance` pixels of `pt`.
pub fn topmost(shapes: &[Shape], pt: Point2, tolerance: f32) -> Option<usize> {
    shapes.iter().rposition(|s| hits(s, pt, tolerance))
}

fn hits(shape: &Shape, pt: Point2, tol: f32) -> bool {
    match shape {
        Shape::Pen { points, stroke } | Shape::Highlighter { points, stroke } => {
            polyline_distance(points, pt) <= stroke.width / 2.0 + tol
        }
        Shape::Line { from, to, stroke } | Shape::Arrow { from, to, stroke } => {
            segment_distance(pt, *from, *to) <= stroke.width / 2.0 + tol
        }
        Shape::Rect { rect, stroke, fill } => {
            (fill.is_some() && inside(rect, pt, tol))
                || rect_outline_distance(rect, pt) <= stroke.width / 2.0 + tol
        }
        Shape::Ellipse { rect, stroke, fill } => {
            let d = ellipse_outline_distance(rect, pt);
            d <= stroke.width / 2.0 + tol || (fill.is_some() && inside_ellipse(rect, pt, tol))
        }
        Shape::Text { .. } => inside(&bounds(shape), pt, tol),
        Shape::Marker { pos, .. } => distance(pt, *pos) <= MARKER_RADIUS + tol,
        Shape::Blur { rect } | Shape::Pixelate { rect } => inside(rect, pt, tol),
    }
}

fn distance(a: Point2, b: Point2) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn segment_distance(p: Point2, a: Point2, b: Point2) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len_sq = dx * dx + dy * dy;
    if len_sq == 0.0 {
        return distance(p, a);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    distance(
        p,
        Point2 {
            x: a.x + t * dx,
            y: a.y + t * dy,
        },
    )
}

fn polyline_distance(points: &[Point2], p: Point2) -> f32 {
    match points {
        [] => f32::INFINITY,
        [only] => distance(p, *only),
        _ => points
            .windows(2)
            .map(|w| segment_distance(p, w[0], w[1]))
            .fold(f32::INFINITY, f32::min),
    }
}

fn corners(rect: &Rect) -> [Point2; 4] {
    let (l, t) = (rect.x as f32, rect.y as f32);
    let (r, b) = (l + rect.w as f32, t + rect.h as f32);
    [
        Point2 { x: l, y: t },
        Point2 { x: r, y: t },
        Point2 { x: r, y: b },
        Point2 { x: l, y: b },
    ]
}

fn rect_outline_distance(rect: &Rect, p: Point2) -> f32 {
    let c = corners(rect);
    (0..4)
        .map(|i| segment_distance(p, c[i], c[(i + 1) % 4]))
        .fold(f32::INFINITY, f32::min)
}

fn inside(rect: &Rect, p: Point2, tol: f32) -> bool {
    let [tl, _, br, _] = corners(rect);
    (tl.x - tol..=br.x + tol).contains(&p.x) && (tl.y - tol..=br.y + tol).contains(&p.y)
}

struct EllipseParams {
    center: Point2,
    rx: f32,
    ry: f32,
}

impl EllipseParams {
    fn new(rect: &Rect) -> Self {
        Self {
            center: Point2 {
                x: rect.x as f32 + rect.w as f32 / 2.0,
                y: rect.y as f32 + rect.h as f32 / 2.0,
            },
            rx: (rect.w as f32 / 2.0).max(0.5),
            ry: (rect.h as f32 / 2.0).max(0.5),
        }
    }

    fn radial(&self, p: Point2) -> f32 {
        ((p.x - self.center.x) / self.rx).hypot((p.y - self.center.y) / self.ry)
    }
}

/// Exact for circles, a close approximation for other ellipses.
fn ellipse_outline_distance(rect: &Rect, p: Point2) -> f32 {
    let e = EllipseParams::new(rect);
    (e.radial(p) - 1.0).abs() * e.rx.min(e.ry)
}

fn inside_ellipse(rect: &Rect, p: Point2, tol: f32) -> bool {
    let e = EllipseParams::new(rect);
    (e.radial(p) - 1.0) * e.rx.min(e.ry) <= tol
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::Stroke;

    fn stroke() -> Stroke {
        Stroke {
            color: [0, 0, 0, 255],
            width: 2.0,
        }
    }

    fn at(x: f32, y: f32) -> Point2 {
        Point2 { x, y }
    }

    fn line() -> Shape {
        Shape::Line {
            from: at(0.0, 0.0),
            to: at(100.0, 0.0),
            stroke: stroke(),
        }
    }

    fn rect(fill: Option<[u8; 4]>) -> Shape {
        Shape::Rect {
            rect: Rect::new(10, 10, 80, 60),
            stroke: stroke(),
            fill,
        }
    }

    #[test]
    fn line_hit_depends_on_distance_to_the_segment() {
        let shapes = [line()];
        assert_eq!(topmost(&shapes, at(50.0, 4.0), 4.0), Some(0));
        assert_eq!(topmost(&shapes, at(50.0, 6.0), 4.0), None);
        assert_eq!(topmost(&shapes, at(104.0, 0.0), 4.0), Some(0));
        assert_eq!(topmost(&shapes, at(106.0, 0.0), 4.0), None);
    }

    #[test]
    fn unfilled_rect_hits_outline_only() {
        let shapes = [rect(None)];
        assert_eq!(topmost(&shapes, at(10.0, 40.0), 2.0), Some(0));
        assert_eq!(topmost(&shapes, at(50.0, 40.0), 2.0), None);
    }

    #[test]
    fn filled_rect_hits_inside() {
        let shapes = [rect(Some([1, 2, 3, 255]))];
        assert_eq!(topmost(&shapes, at(50.0, 40.0), 2.0), Some(0));
        assert_eq!(topmost(&shapes, at(120.0, 40.0), 2.0), None);
    }

    #[test]
    fn ellipse_outline_and_fill() {
        let rect = Rect::new(0, 0, 100, 100);
        let hollow = [Shape::Ellipse {
            rect,
            stroke: stroke(),
            fill: None,
        }];
        assert_eq!(topmost(&hollow, at(100.0, 50.0), 2.0), Some(0));
        assert_eq!(topmost(&hollow, at(50.0, 50.0), 2.0), None);
        let filled = [Shape::Ellipse {
            rect,
            stroke: stroke(),
            fill: Some([0; 4]),
        }];
        assert_eq!(topmost(&filled, at(50.0, 50.0), 2.0), Some(0));
        assert_eq!(topmost(&filled, at(2.0, 2.0), 2.0), None);
    }

    #[test]
    fn marker_text_and_pen_hits() {
        let marker = Shape::Marker {
            n: 1,
            pos: at(50.0, 50.0),
            color: [0; 4],
        };
        let text = Shape::Text {
            pos: at(0.0, 100.0),
            text: "Hello".into(),
            size: 20.0,
            color: [0; 4],
        };
        let pen = Shape::Pen {
            points: vec![at(200.0, 0.0), at(200.0, 50.0)],
            stroke: stroke(),
        };
        let shapes = [marker, text, pen];
        assert_eq!(topmost(&shapes, at(60.0, 50.0), 0.0), Some(0));
        assert_eq!(topmost(&shapes, at(10.0, 110.0), 0.0), Some(1));
        assert_eq!(topmost(&shapes, at(201.0, 25.0), 0.0), Some(2));
        assert_eq!(topmost(&shapes, at(300.0, 300.0), 0.0), None);
    }

    #[test]
    fn topmost_prefers_the_later_shape() {
        let shapes = [
            rect(Some([0; 4])),
            Shape::Blur {
                rect: Rect::new(0, 0, 50, 50),
            },
        ];
        assert_eq!(topmost(&shapes, at(20.0, 20.0), 0.0), Some(1));
    }
}
