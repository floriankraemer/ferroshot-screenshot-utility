//! Live preview of the gesture in progress, the selection frame and the crop overlay.

use super::viewport::Projection;
use crate::views::selection;
use egui::{Color32, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, vec2};
use ferroshot_app::editor::Editor;
use ferroshot_app::region::Handle;
use ferroshot_core::annotate::{Shape, bounds};
use ferroshot_core::geometry::Rect as PixelRect;

const HIGHLIGHT_ALPHA: f32 = 0.5;
const EFFECT_TINT: Color32 = Color32::from_rgba_premultiplied(40, 40, 40, 60);

fn color(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

fn stroke(proj: &Projection, s: &ferroshot_core::annotate::Stroke) -> Stroke {
    Stroke::new((s.width * proj.zoom).max(1.0), color(s.color))
}

/// The shape being dragged out. Text and markers are placed in one step and need no preview.
pub fn preview(painter: &Painter, proj: &Projection, shape: &Shape) {
    match shape {
        Shape::Pen { points, stroke: s } => polyline(painter, proj, points, stroke(proj, s)),
        Shape::Highlighter { points, stroke: s } => {
            let faded = stroke(proj, s).color.gamma_multiply(HIGHLIGHT_ALPHA);
            polyline(
                painter,
                proj,
                points,
                Stroke::new(stroke(proj, s).width, faded),
            );
        }
        Shape::Line {
            from,
            to,
            stroke: s,
        } => {
            painter.line_segment(
                [proj.to_screen(*from), proj.to_screen(*to)],
                stroke(proj, s),
            );
        }
        Shape::Arrow {
            from,
            to,
            stroke: s,
        } => {
            let (a, b) = (proj.to_screen(*from), proj.to_screen(*to));
            painter.arrow(a, b - a, stroke(proj, s));
        }
        Shape::Rect {
            rect,
            stroke: s,
            fill,
        } => {
            let fill = fill.map_or(Color32::TRANSPARENT, color);
            painter.rect(
                proj.rect_to_screen(rect),
                0.0,
                fill,
                stroke(proj, s),
                StrokeKind::Middle,
            );
        }
        Shape::Ellipse {
            rect,
            stroke: s,
            fill,
        } => ellipse(painter, proj.rect_to_screen(rect), stroke(proj, s), *fill),
        Shape::Blur { rect } | Shape::Pixelate { rect } => {
            effect_area(painter, proj.rect_to_screen(rect))
        }
        Shape::Text { .. } | Shape::Marker { .. } => {}
    }
}

fn polyline(
    painter: &Painter,
    proj: &Projection,
    points: &[ferroshot_core::annotate::Point2],
    stroke: Stroke,
) {
    let screen: Vec<Pos2> = points.iter().map(|p| proj.to_screen(*p)).collect();
    painter.add(egui::Shape::line(screen, stroke));
}

fn ellipse(painter: &Painter, area: Rect, stroke: Stroke, fill: Option<[u8; 4]>) {
    let radius: Vec2 = area.size() / 2.0;
    if let Some(fill) = fill {
        painter.add(egui::Shape::ellipse_filled(
            area.center(),
            radius,
            color(fill),
        ));
    }
    painter.add(egui::Shape::ellipse_stroke(area.center(), radius, stroke));
}

fn effect_area(painter: &Painter, area: Rect) {
    painter.rect_filled(area, 0.0, EFFECT_TINT);
    painter.rect_stroke(
        area,
        0.0,
        Stroke::new(1.0, Color32::WHITE),
        StrokeKind::Outside,
    );
}

/// Frame around the selected shape, following the pointer while it is dragged.
pub fn selection_frame(painter: &Painter, proj: &Projection, editor: &Editor, accent: Color32) {
    let Some(shape) = editor
        .selection()
        .and_then(|i| editor.document().shapes.get(i))
    else {
        return;
    };
    let (dx, dy) = editor.move_offset();
    let area = proj.rect_to_screen(&bounds(shape));
    let moved = area.translate(vec2(dx, dy) * proj.zoom).expand(3.0);
    painter.rect_stroke(moved, 0.0, Stroke::new(1.5, accent), StrokeKind::Outside);
}

/// The crop area with everything outside dimmed and a handle on each corner and edge.
pub fn crop(painter: &Painter, proj: &Projection, image: Rect, crop: &PixelRect, accent: Color32) {
    let area = proj.rect_to_screen(crop);
    selection::paint_dim(painter, image, Some(area));
    selection::paint_frame(painter, area, Color32::WHITE);
    let centers = Handle::ALL.map(|handle| {
        let at = handle.position(crop);
        proj.to_screen(ferroshot_core::annotate::Point2 {
            x: at.x as f32,
            y: at.y as f32,
        })
    });
    selection::paint_handles(painter, centers, accent);
}
