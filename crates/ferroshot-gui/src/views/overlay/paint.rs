//! The selection on one overlay window: dimmed surroundings, frame, handles and the size readout.

use super::geometry;
use crate::views::selection;
use egui::{Color32, FontId, Painter, Pos2, Rect, Vec2, pos2, vec2};
use ferroshot_app::i18n::tr;
use ferroshot_app::region::Handle;
use ferroshot_core::geometry::Rect as PixelRect;

const READOUT_GAP: f32 = 6.0;
const READOUT_PAD: f32 = 4.0;

/// Where to draw the size readout of `selection`: above its top-left corner, or inside it when
/// there is no room above.
pub fn readout_origin(selection: Rect, size: Vec2, bounds: Rect) -> Pos2 {
    let above = selection.min.y - READOUT_GAP - size.y;
    let y = if above >= bounds.min.y {
        above
    } else {
        selection.min.y + READOUT_GAP
    };
    let x = selection
        .min
        .x
        .clamp(bounds.min.x, (bounds.max.x - size.x).max(bounds.min.x));
    pos2(x, y)
}

pub struct Scene<'a> {
    pub painter: &'a Painter,
    pub bounds: Rect,
    pub monitor: PixelRect,
    pub pixels_per_point: f32,
    pub accent: Color32,
}

impl Scene<'_> {
    pub fn paint(&self, region: Option<PixelRect>) {
        let area = region
            .filter(|r| !r.is_empty())
            .map(|r| geometry::rect_to_window(&self.monitor, &r, self.pixels_per_point));
        selection::paint_dim(self.painter, self.bounds, area);
        let (Some(area), Some(region)) = (area, region) else {
            return;
        };
        selection::paint_frame(self.painter, area, self.accent);
        self.handles(&region);
        self.readout(area, &region);
    }

    fn handles(&self, region: &PixelRect) {
        let centers = Handle::ALL
            .map(|h| geometry::to_window(&self.monitor, h.position(region), self.pixels_per_point));
        selection::paint_handles(self.painter, centers, self.accent);
    }

    fn readout(&self, area: Rect, region: &PixelRect) {
        let (w, h) = (region.w.to_string(), region.h.to_string());
        let text = tr("region.size", &[("w", &w), ("h", &h)]);
        let galley = self
            .painter
            .layout_no_wrap(text, FontId::monospace(13.0), Color32::WHITE);
        let size = galley.size() + Vec2::splat(READOUT_PAD * 2.0);
        let origin = readout_origin(area, size, self.bounds);
        let backdrop = Rect::from_min_size(origin, size);
        self.painter
            .rect_filled(backdrop, 3.0, Color32::from_black_alpha(200));
        self.painter.galley(
            origin + vec2(READOUT_PAD, READOUT_PAD),
            galley,
            Color32::WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(500.0, 300.0));
    const SIZE: Vec2 = vec2(80.0, 20.0);

    #[test]
    fn the_readout_sits_above_the_selection() {
        let area = Rect::from_min_max(pos2(100.0, 100.0), pos2(200.0, 200.0));
        assert_eq!(readout_origin(area, SIZE, BOUNDS), pos2(100.0, 74.0));
    }

    #[test]
    fn at_the_top_edge_the_readout_moves_inside_the_selection() {
        let area = Rect::from_min_max(pos2(100.0, 10.0), pos2(200.0, 200.0));
        assert_eq!(readout_origin(area, SIZE, BOUNDS), pos2(100.0, 16.0));
    }

    #[test]
    fn the_readout_stays_inside_the_window_horizontally() {
        let area = Rect::from_min_max(pos2(480.0, 100.0), pos2(500.0, 200.0));
        assert_eq!(readout_origin(area, SIZE, BOUNDS).x, 420.0);
    }
}
