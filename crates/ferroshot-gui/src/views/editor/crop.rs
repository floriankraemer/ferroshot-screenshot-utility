//! Adjusting the pending crop rectangle with the mouse, in image pixels.

use ferroshot_app::region::{Handle, RegionSelector};
use ferroshot_core::annotate::Point2;
use ferroshot_core::geometry::{Point, Rect};

/// How close to a handle, in screen points, the pointer still grabs it.
const GRAB_POINTS: f32 = 10.0;

pub fn pixel(p: Point2) -> Point {
    Point {
        x: p.x.round() as i32,
        y: p.y.round() as i32,
    }
}

pub fn handle_at(rect: &Rect, pos: Point2, zoom: f32) -> Option<Handle> {
    let near = |handle: &Handle| {
        let at = handle.position(rect);
        (at.x as f32 - pos.x).abs() * zoom <= GRAB_POINTS
            && (at.y as f32 - pos.y).abs() * zoom <= GRAB_POINTS
    };
    Handle::ALL.into_iter().find(near)
}

/// Whether a press at `pos` adjusts the rectangle rather than starting a new one.
pub fn grabs(rect: &Rect, pos: Point2, zoom: f32) -> bool {
    handle_at(rect, pos, zoom).is_some() || rect.contains(pixel(pos))
}

/// The pixel to press at: the exact handle center when a handle is near, so the selector grabs it
/// whatever the zoom.
pub fn grab_point(rect: &Rect, pos: Point2, zoom: f32) -> Point {
    handle_at(rect, pos, zoom).map_or_else(|| pixel(pos), |handle| handle.position(rect))
}

/// A selector limited to the image that already holds `rect`.
pub fn selector(rect: Rect, image: (u32, u32)) -> RegionSelector {
    let mut selector = RegionSelector::new(Rect::new(0, 0, image.0, image.1));
    selector.press(Point {
        x: rect.x,
        y: rect.y,
    });
    selector.release(Point {
        x: rect.right() as i32,
        y: rect.bottom() as i32,
    });
    selector
}

#[cfg(test)]
mod tests {
    use super::*;

    const CROP: Rect = Rect::new(20, 20, 40, 30);

    fn at(x: f32, y: f32) -> Point2 {
        Point2 { x, y }
    }

    #[test]
    fn a_handle_is_grabbed_within_a_screen_distance_that_does_not_depend_on_zoom() {
        assert_eq!(
            handle_at(&CROP, at(22.0, 22.0), 1.0),
            Some(Handle::NorthWest)
        );
        assert_eq!(handle_at(&CROP, at(32.0, 35.0), 1.0), None);
        assert_eq!(
            handle_at(&CROP, at(32.0, 35.0), 0.25),
            Some(Handle::NorthWest)
        );
        assert_eq!(handle_at(&CROP, at(22.0, 22.0), 8.0), None);
    }

    #[test]
    fn grabbing_snaps_to_the_handle_center() {
        assert_eq!(
            grab_point(&CROP, at(61.0, 49.0), 1.0),
            Point { x: 60, y: 50 }
        );
        assert_eq!(
            grab_point(&CROP, at(40.4, 33.6), 1.0),
            Point { x: 40, y: 34 }
        );
    }

    #[test]
    fn the_body_and_the_handles_adjust_but_the_outside_starts_a_new_crop() {
        assert!(grabs(&CROP, at(40.0, 35.0), 1.0));
        assert!(grabs(&CROP, at(19.0, 20.0), 1.0));
        assert!(!grabs(&CROP, at(90.0, 90.0), 1.0));
    }

    #[test]
    fn dragging_a_handle_of_the_seeded_selector_resizes_the_crop() {
        let mut selector = selector(CROP, (100, 80));
        assert_eq!(selector.rect(), Some(CROP));
        selector.press(grab_point(&CROP, at(60.0, 50.0), 1.0));
        selector.drag_to(Point { x: 90, y: 70 });
        selector.release(Point { x: 90, y: 70 });
        assert_eq!(selector.rect(), Some(Rect::new(20, 20, 70, 50)));
    }

    #[test]
    fn dragging_the_body_moves_the_crop_inside_the_image() {
        let mut selector = selector(CROP, (100, 80));
        selector.press(Point { x: 40, y: 35 });
        selector.drag_to(Point { x: 200, y: 200 });
        selector.release(Point { x: 200, y: 200 });
        assert_eq!(selector.rect(), Some(Rect::new(60, 50, 40, 30)));
    }
}
