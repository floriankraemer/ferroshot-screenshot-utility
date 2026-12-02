//! Pure mapping between image pixels and canvas points, and the zoom and pan state behind it.

use egui::{Pos2, Rect, Vec2, pos2, vec2};
use ferroshot_core::annotate::Point2;
use ferroshot_core::geometry::Rect as PixelRect;

pub const MIN_ZOOM: f32 = 0.05;
pub const MAX_ZOOM: f32 = 32.0;
const ZOOM_STEP: f32 = 1.25;

/// Where the image sits on screen: `origin` is the screen position of image pixel (0, 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    pub origin: Pos2,
    pub zoom: f32,
}

impl Projection {
    pub fn to_screen(self, p: Point2) -> Pos2 {
        pos2(
            self.origin.x + p.x * self.zoom,
            self.origin.y + p.y * self.zoom,
        )
    }

    pub fn to_image(self, p: Pos2) -> Point2 {
        Point2 {
            x: (p.x - self.origin.x) / self.zoom,
            y: (p.y - self.origin.y) / self.zoom,
        }
    }

    /// Aligns the origin to physical pixels so the image is not resampled by a fractional offset.
    pub fn snapped(self, pixels_per_point: f32) -> Self {
        let snap = |v: f32| (v * pixels_per_point).round() / pixels_per_point;
        Self {
            origin: pos2(snap(self.origin.x), snap(self.origin.y)),
            ..self
        }
    }

    pub fn rect_to_screen(&self, r: &PixelRect) -> Rect {
        let corner = |x: i64, y: i64| {
            self.to_screen(Point2 {
                x: x as f32,
                y: y as f32,
            })
        };
        Rect::from_min_max(
            corner(i64::from(r.x), i64::from(r.y)),
            corner(r.right(), r.bottom()),
        )
    }
}

/// Zoom that shows the whole image in the canvas, never enlarging it past 100%.
pub fn fit_zoom(image: Vec2, canvas: Vec2) -> f32 {
    if image.x <= 0.0 || image.y <= 0.0 {
        return 1.0;
    }
    (canvas.x / image.x)
        .min(canvas.y / image.y)
        .clamp(MIN_ZOOM, 1.0)
}

/// Centers an image that fits the canvas along one axis; otherwise keeps it covering the canvas.
fn clamp_axis(offset: f32, scaled: f32, canvas: f32) -> f32 {
    if scaled <= canvas {
        return (canvas - scaled) / 2.0;
    }
    offset.clamp(canvas - scaled, 0.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    fit: bool,
    zoom: f32,
    offset: Vec2,
}

impl Default for View {
    fn default() -> Self {
        Self {
            fit: true,
            zoom: 1.0,
            offset: Vec2::ZERO,
        }
    }
}

impl View {
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn is_fit(&self) -> bool {
        self.fit
    }

    /// Applies the fit mode and keeps the image inside the canvas. Call once per frame before use.
    pub fn layout(&mut self, image: Vec2, canvas: Vec2) {
        if self.fit {
            self.zoom = fit_zoom(image, canvas);
        }
        let scaled = image * self.zoom;
        self.offset = vec2(
            clamp_axis(self.offset.x, scaled.x, canvas.x),
            clamp_axis(self.offset.y, scaled.y, canvas.y),
        );
    }

    pub fn projection(&self, canvas_min: Pos2) -> Projection {
        Projection {
            origin: canvas_min + self.offset,
            zoom: self.zoom,
        }
    }

    pub fn fit_window(&mut self) {
        self.fit = true;
    }

    /// Scales by `factor`, keeping the image point under `anchor` (relative to the canvas) in place.
    pub fn zoom_by(&mut self, factor: f32, anchor: Vec2) {
        self.zoom_to(self.zoom * factor, anchor);
    }

    pub fn zoom_to(&mut self, zoom: f32, anchor: Vec2) {
        let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let ratio = zoom / self.zoom;
        self.offset = anchor - (anchor - self.offset) * ratio;
        self.zoom = zoom;
        self.fit = false;
    }

    /// One zoom step towards larger (`closer`) or smaller.
    pub fn step(&mut self, closer: bool, anchor: Vec2) {
        let factor = if closer { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
        self.zoom_by(factor, anchor);
    }

    pub fn pan_by(&mut self, delta: Vec2) {
        self.offset += delta;
        self.fit = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: Vec2 = vec2(800.0, 600.0);

    #[test]
    fn a_large_image_is_scaled_down_to_fit_and_a_small_one_stays_at_100_percent() {
        assert_eq!(fit_zoom(vec2(1600.0, 600.0), CANVAS), 0.5);
        assert_eq!(fit_zoom(vec2(400.0, 300.0), CANVAS), 1.0);
        assert_eq!(fit_zoom(vec2(0.0, 0.0), CANVAS), 1.0);
    }

    #[test]
    fn a_fitting_image_is_centered() {
        let mut view = View::default();
        view.layout(vec2(400.0, 300.0), CANVAS);
        let p = view.projection(pos2(10.0, 20.0));
        assert_eq!(p.origin, pos2(210.0, 170.0));
    }

    #[test]
    fn the_projection_round_trips() {
        let p = Projection {
            origin: pos2(30.0, 40.0),
            zoom: 2.5,
        };
        let image = Point2 { x: 12.0, y: 7.0 };
        assert_eq!(p.to_image(p.to_screen(image)), image);
    }

    #[test]
    fn a_pixel_rectangle_maps_to_its_screen_corners() {
        let p = Projection {
            origin: pos2(100.0, 100.0),
            zoom: 2.0,
        };
        let r = p.rect_to_screen(&PixelRect::new(10, 20, 30, 40));
        assert_eq!(
            r,
            Rect::from_min_max(pos2(120.0, 140.0), pos2(180.0, 220.0))
        );
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_fixed() {
        let mut view = View::default();
        view.layout(vec2(2000.0, 2000.0), CANVAS);
        view.zoom_to(1.0, vec2(400.0, 300.0));
        view.layout(vec2(2000.0, 2000.0), CANVAS);
        let anchor = vec2(250.0, 180.0);
        let before = view.projection(Pos2::ZERO).to_image(anchor.to_pos2());
        view.zoom_by(2.0, anchor);
        view.layout(vec2(2000.0, 2000.0), CANVAS);
        let after = view.projection(Pos2::ZERO).to_image(anchor.to_pos2());
        assert!((before.x - after.x).abs() < 0.01 && (before.y - after.y).abs() < 0.01);
        assert_eq!(view.zoom(), 2.0);
        assert!(!view.is_fit());
    }

    #[test]
    fn zoom_is_limited() {
        let mut view = View::default();
        view.zoom_to(1000.0, Vec2::ZERO);
        assert_eq!(view.zoom(), MAX_ZOOM);
        view.zoom_to(0.0, Vec2::ZERO);
        assert_eq!(view.zoom(), MIN_ZOOM);
    }

    #[test]
    fn panning_cannot_leave_the_image() {
        let mut view = View::default();
        view.layout(vec2(2000.0, 2000.0), CANVAS);
        view.zoom_to(1.0, Vec2::ZERO);
        view.pan_by(vec2(5000.0, 5000.0));
        view.layout(vec2(2000.0, 2000.0), CANVAS);
        assert_eq!(view.projection(Pos2::ZERO).origin, Pos2::ZERO);
        view.pan_by(vec2(-9000.0, -9000.0));
        view.layout(vec2(2000.0, 2000.0), CANVAS);
        assert_eq!(view.projection(Pos2::ZERO).origin, pos2(-1200.0, -1400.0));
    }

    #[test]
    fn fit_returns_after_manual_zoom() {
        let mut view = View::default();
        view.step(true, Vec2::ZERO);
        assert!(!view.is_fit());
        view.fit_window();
        view.layout(vec2(1600.0, 1200.0), CANVAS);
        assert!(view.is_fit());
        assert_eq!(view.zoom(), 0.5);
    }

    #[test]
    fn steps_scale_by_a_fixed_factor() {
        let mut view = View::default();
        view.step(true, Vec2::ZERO);
        assert_eq!(view.zoom(), ZOOM_STEP);
        view.step(false, Vec2::ZERO);
        assert!((view.zoom() - 1.0).abs() < 1e-6);
    }
}
