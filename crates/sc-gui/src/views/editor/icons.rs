//! Toolbar icons: Lucide strokes (vendored in `third_party/lucide`), drawn with the painter so they
//! follow the theme colors and stay sharp at any scale.

use egui::{Color32, Painter, Pos2, Rect, Response, Role, Sense, Stroke, Ui, WidgetInfo, vec2};
use icon_theme::svg_polylines;
use sc_app::editor::Tool;
use std::collections::HashMap;

const VIEWBOX: f32 = 24.0;
const BUTTON_SIZE: f32 = 32.0;
const ICON_SIZE: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Select,
    Pen,
    Highlighter,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Text,
    Marker,
    Blur,
    Pixelate,
    Crop,
    Undo,
    Redo,
    Fit,
    ZoomIn,
    ZoomOut,
    Apply,
    Discard,
    Revert,
}

impl Icon {
    pub fn of(tool: Tool) -> Self {
        match tool {
            Tool::Select => Self::Select,
            Tool::Pen => Self::Pen,
            Tool::Highlighter => Self::Highlighter,
            Tool::Line => Self::Line,
            Tool::Arrow => Self::Arrow,
            Tool::Rect => Self::Rect,
            Tool::Ellipse => Self::Ellipse,
            Tool::Text => Self::Text,
            Tool::Marker => Self::Marker,
            Tool::Blur => Self::Blur,
            Tool::Pixelate => Self::Pixelate,
            Tool::Crop => Self::Crop,
        }
    }

    const ALL: [Icon; 20] = [
        Self::Select,
        Self::Pen,
        Self::Highlighter,
        Self::Line,
        Self::Arrow,
        Self::Rect,
        Self::Ellipse,
        Self::Text,
        Self::Marker,
        Self::Blur,
        Self::Pixelate,
        Self::Crop,
        Self::Undo,
        Self::Redo,
        Self::Fit,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::Apply,
        Self::Discard,
        Self::Revert,
    ];

    fn svg(self) -> &'static [u8] {
        macro_rules! lucide {
            ($name:literal) => {
                include_bytes!(concat!("../../../../../third_party/lucide/", $name, ".svg"))
            };
        }
        match self {
            Self::Select => lucide!("mouse-pointer-2"),
            Self::Pen => lucide!("pencil"),
            Self::Highlighter => lucide!("highlighter"),
            Self::Line => lucide!("minus"),
            Self::Arrow => lucide!("arrow-up-right"),
            Self::Rect => lucide!("square"),
            Self::Ellipse => lucide!("circle"),
            Self::Text => lucide!("type"),
            Self::Marker => lucide!("hash"),
            Self::Blur => lucide!("droplet"),
            Self::Pixelate => lucide!("grid-3x3"),
            Self::Crop => lucide!("crop"),
            Self::Undo => lucide!("undo-2"),
            Self::Redo => lucide!("redo-2"),
            Self::Fit => lucide!("maximize"),
            Self::ZoomIn => lucide!("zoom-in"),
            Self::ZoomOut => lucide!("zoom-out"),
            Self::Apply => lucide!("check"),
            Self::Discard => lucide!("x"),
            Self::Revert => lucide!("rotate-ccw"),
        }
    }
}

type Polylines = Vec<Vec<[f32; 2]>>;

pub struct Icons {
    lines: HashMap<Icon, Polylines>,
}

impl Icons {
    pub fn load() -> Self {
        let lines = Icon::ALL
            .into_iter()
            .map(|icon| (icon, polylines(icon)))
            .collect();
        Self { lines }
    }

    fn paint(&self, painter: &Painter, icon: Icon, area: Rect, color: Color32) {
        let scale = area.width() / VIEWBOX;
        let stroke = Stroke::new(2.0 * scale, color);
        let at = |p: &[f32; 2]| Pos2::new(area.min.x + p[0] * scale, area.min.y + p[1] * scale);
        for line in self.lines.get(&icon).into_iter().flatten() {
            painter.add(egui::Shape::line(line.iter().map(at).collect(), stroke));
        }
    }

    /// A square toggle button. `label` names it for screen readers and the tooltip.
    pub fn button(&self, ui: &mut Ui, icon: Icon, selected: bool, label: &str) -> Response {
        let (rect, response) =
            ui.allocate_exact_size(vec2(BUTTON_SIZE, BUTTON_SIZE), Sense::click());
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
        let visuals = ui.style().interact_selectable(&response, selected);
        let painter = ui.painter();
        painter.rect(
            rect,
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let area = Rect::from_center_size(rect.center(), vec2(ICON_SIZE, ICON_SIZE));
        self.paint(painter, icon, area, visuals.fg_stroke.color);
        response.on_hover_text(label)
    }
}

fn polylines(icon: Icon) -> Polylines {
    svg_polylines(icon.svg()).unwrap_or_else(|err| {
        log::warn!("toolbar icon {icon:?} cannot be drawn: {err}");
        Vec::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_strokes_inside_the_view_box() {
        for icon in Icon::ALL {
            let lines = polylines(icon);
            assert!(!lines.is_empty(), "{icon:?}");
            let inside = |p: &[f32; 2]| p.iter().all(|c| (0.0..=VIEWBOX).contains(c));
            assert!(lines.iter().flatten().all(inside), "{icon:?}");
        }
    }

    #[test]
    fn every_tool_has_its_own_icon() {
        let icons: std::collections::HashSet<_> = Tool::ALL.into_iter().map(Icon::of).collect();
        assert_eq!(icons.len(), Tool::ALL.len());
    }
}
