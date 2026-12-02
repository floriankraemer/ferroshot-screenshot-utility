//! Pure mapping between the virtual desktop (physical pixels, origin may be negative) and the
//! points of one overlay window.

use egui::{Pos2, Rect, Vec2, pos2, vec2};
use ferroshot_core::capture::Capture;
use ferroshot_core::geometry::{Monitor, Point, Rect as PixelRect};

/// The density to size a window with: the one egui reports for the window once it exists, else the
/// one the capture backend reported for the monitor, else 1.
pub fn pixels_per_point(native: Option<f32>, reported: f32) -> f32 {
    [native, Some(reported)]
        .into_iter()
        .flatten()
        .find(|scale| scale.is_finite() && *scale > 0.0)
        .unwrap_or(1.0)
}

/// The monitors to cover, or one stand-in for the whole capture when the backend reported none.
pub fn monitors_of(capture: &Capture) -> Vec<Monitor> {
    if !capture.monitors.is_empty() {
        return capture.monitors.clone();
    }
    vec![Monitor {
        id: 0,
        name: String::new(),
        rect: capture.origin,
        scale: 1.0,
        primary: true,
    }]
}

/// Position and size, in points, of the window that covers `monitor`.
pub fn window_for(monitor: &Monitor, scale: f32) -> (Pos2, Vec2) {
    let r = &monitor.rect;
    (
        pos2(r.x as f32 / scale, r.y as f32 / scale),
        vec2(r.w as f32 / scale, r.h as f32 / scale),
    )
}

/// The desktop pixel at `pos` points from the window's top-left corner.
pub fn to_desktop(monitor: &PixelRect, pos: Pos2, pixels_per_point: f32) -> Point {
    Point {
        x: monitor
            .x
            .saturating_add((pos.x * pixels_per_point).round() as i32),
        y: monitor
            .y
            .saturating_add((pos.y * pixels_per_point).round() as i32),
    }
}

pub fn to_window(monitor: &PixelRect, p: Point, pixels_per_point: f32) -> Pos2 {
    pos2(
        (i64::from(p.x) - i64::from(monitor.x)) as f32 / pixels_per_point,
        (i64::from(p.y) - i64::from(monitor.y)) as f32 / pixels_per_point,
    )
}

pub fn rect_to_window(monitor: &PixelRect, r: &PixelRect, pixels_per_point: f32) -> Rect {
    let corner = |x: i64, y: i64| {
        let at = Point {
            x: x as i32,
            y: y as i32,
        };
        to_window(monitor, at, pixels_per_point)
    };
    Rect::from_min_max(
        corner(i64::from(r.x), i64::from(r.y)),
        corner(r.right(), r.bottom()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    fn monitor(id: u32, rect: PixelRect, scale: f32) -> Monitor {
        Monitor {
            id,
            name: String::new(),
            rect,
            scale,
            primary: id == 0,
        }
    }

    #[test]
    fn a_monitor_left_of_the_primary_keeps_its_negative_origin() {
        let left = monitor(1, PixelRect::new(-1920, 0, 1920, 1080), 1.0);
        let (pos, size) = window_for(&left, 1.0);
        assert_eq!((pos, size), (pos2(-1920.0, 0.0), vec2(1920.0, 1080.0)));
        let p = to_desktop(&left.rect, pos2(10.0, 20.0), 1.0);
        assert_eq!(p, Point { x: -1910, y: 20 });
    }

    #[test]
    fn a_hidpi_monitor_is_half_as_many_points_as_pixels() {
        let hidpi = monitor(2, PixelRect::new(1920, 0, 3840, 2160), 2.0);
        let (pos, size) = window_for(&hidpi, 2.0);
        assert_eq!((pos, size), (pos2(960.0, 0.0), vec2(1920.0, 1080.0)));
        assert_eq!(
            to_desktop(&hidpi.rect, pos2(100.5, 50.0), 2.0),
            Point { x: 2121, y: 100 }
        );
    }

    #[test]
    fn the_density_egui_reports_wins_over_the_one_the_backend_reported() {
        assert_eq!(pixels_per_point(Some(1.5), 2.0), 1.5);
        assert_eq!(pixels_per_point(None, 2.0), 2.0);
        assert_eq!(pixels_per_point(Some(0.0), 2.0), 2.0);
        assert_eq!(pixels_per_point(Some(f32::NAN), 0.0), 1.0);
        assert_eq!(pixels_per_point(None, f32::INFINITY), 1.0);
    }

    #[test]
    fn a_window_is_sized_from_the_density_it_is_given_not_the_monitor_scale() {
        let monitor = monitor(2, PixelRect::new(1500, 0, 3000, 1500), 1.0);
        let (pos, size) = window_for(&monitor, 1.5);
        assert_eq!((pos, size), (pos2(1000.0, 0.0), vec2(2000.0, 1000.0)));
    }

    #[test]
    fn desktop_and_window_mapping_are_inverse_on_whole_pixels() {
        let rect = PixelRect::new(-1440, 200, 1440, 900);
        let p = Point { x: -1000, y: 500 };
        assert_eq!(to_desktop(&rect, to_window(&rect, p, 1.5), 1.5), p);
    }

    #[test]
    fn a_region_maps_to_the_window_of_its_monitor() {
        let monitor = PixelRect::new(-1920, 0, 1920, 1080);
        let region = PixelRect::new(-1900, 100, 200, 100);
        let r = rect_to_window(&monitor, &region, 1.0);
        assert_eq!(r, Rect::from_min_max(pos2(20.0, 100.0), pos2(220.0, 200.0)));
    }

    #[test]
    fn without_reported_monitors_the_capture_itself_is_one() {
        let capture = Capture {
            image: RgbaImage::new(40, 30),
            origin: PixelRect::new(-40, -30, 40, 30),
            monitors: Vec::new(),
            title: None,
        };
        let monitors = monitors_of(&capture);
        assert_eq!(monitors.len(), 1);
        assert_eq!(monitors[0].rect, capture.origin);
    }
}
