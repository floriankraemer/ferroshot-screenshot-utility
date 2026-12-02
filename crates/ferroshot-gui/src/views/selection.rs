//! Pieces shared by the crop rectangle of the editor and the region overlay.

use egui::{Color32, CursorIcon, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2};
use ferroshot_app::region::Handle;

pub const HANDLE_SIZE: f32 = 8.0;
const DIM: Color32 = Color32::from_black_alpha(140);

pub fn handle_cursor(handle: Handle) -> CursorIcon {
    match handle {
        Handle::NorthWest | Handle::SouthEast => CursorIcon::ResizeNwSe,
        Handle::NorthEast | Handle::SouthWest => CursorIcon::ResizeNeSw,
        Handle::North | Handle::South => CursorIcon::ResizeVertical,
        Handle::East | Handle::West => CursorIcon::ResizeHorizontal,
    }
}

/// The parts of `bounds` that lie outside `hole`; all of `bounds` when there is no hole.
pub fn dim_rects(bounds: Rect, hole: Option<Rect>) -> Vec<Rect> {
    let hole = hole
        .map(|h| h.intersect(bounds))
        .filter(|h| h.is_positive());
    let Some(hole) = hole else {
        return vec![bounds];
    };
    [
        Rect::from_min_max(bounds.min, pos2(bounds.max.x, hole.min.y)),
        Rect::from_min_max(pos2(bounds.min.x, hole.max.y), bounds.max),
        Rect::from_min_max(pos2(bounds.min.x, hole.min.y), pos2(hole.min.x, hole.max.y)),
        Rect::from_min_max(pos2(hole.max.x, hole.min.y), pos2(bounds.max.x, hole.max.y)),
    ]
    .into_iter()
    .filter(|r| r.is_positive())
    .collect()
}

pub fn paint_dim(painter: &Painter, bounds: Rect, hole: Option<Rect>) {
    for rect in dim_rects(bounds, hole) {
        painter.rect_filled(rect, 0.0, DIM);
    }
}

pub fn paint_frame(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, color), StrokeKind::Outside);
}

pub fn paint_handles(painter: &Painter, centers: impl IntoIterator<Item = Pos2>, accent: Color32) {
    let half = Vec2::splat(HANDLE_SIZE / 2.0);
    for center in centers {
        let square = Rect::from_min_max(center - half, center + half);
        painter.rect_filled(square, 0.0, Color32::WHITE);
        painter.rect_stroke(square, 0.0, Stroke::new(1.0, accent), StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
    }

    fn area(rects: &[Rect]) -> f32 {
        rects.iter().map(Rect::area).sum()
    }

    #[test]
    fn without_a_hole_everything_is_dimmed() {
        let bounds = rect(0.0, 0.0, 100.0, 50.0);
        assert_eq!(dim_rects(bounds, None), vec![bounds]);
        assert_eq!(
            dim_rects(bounds, Some(rect(200.0, 200.0, 210.0, 210.0))),
            vec![bounds]
        );
    }

    #[test]
    fn the_dimmed_parts_surround_the_hole_without_overlap() {
        let bounds = rect(0.0, 0.0, 100.0, 50.0);
        let hole = rect(10.0, 10.0, 40.0, 30.0);
        let parts = dim_rects(bounds, Some(hole));
        assert_eq!(parts.len(), 4);
        assert_eq!(area(&parts), bounds.area() - hole.area());
    }

    #[test]
    fn a_hole_touching_the_edge_leaves_fewer_parts() {
        let bounds = rect(0.0, 0.0, 100.0, 50.0);
        let parts = dim_rects(bounds, Some(rect(0.0, 0.0, 100.0, 20.0)));
        assert_eq!(parts, vec![rect(0.0, 20.0, 100.0, 50.0)]);
    }

    #[test]
    fn a_hole_larger_than_the_bounds_is_clipped() {
        let bounds = rect(0.0, 0.0, 100.0, 50.0);
        assert!(dim_rects(bounds, Some(rect(-10.0, -10.0, 500.0, 500.0))).is_empty());
    }
}
