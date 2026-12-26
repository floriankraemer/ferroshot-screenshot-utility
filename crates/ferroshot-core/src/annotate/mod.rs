//! Annotation model drawn over a captured image. All coordinates are image pixels.

use crate::geometry::Rect;
use serde::{Deserialize, Serialize};

mod effects;
mod history;
mod hit;
mod ops;
mod render;
mod shapes;
mod text;

pub use ops::HIT_TOLERANCE;
pub use shapes::{bounds, translate};
pub use text::{Layout, layout, rasterize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub color: [u8; 4],
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Pen {
        points: Vec<Point2>,
        stroke: Stroke,
    },
    Highlighter {
        points: Vec<Point2>,
        stroke: Stroke,
    },
    Line {
        from: Point2,
        to: Point2,
        stroke: Stroke,
    },
    Arrow {
        from: Point2,
        to: Point2,
        stroke: Stroke,
    },
    Rect {
        rect: Rect,
        stroke: Stroke,
        fill: Option<[u8; 4]>,
    },
    Ellipse {
        rect: Rect,
        stroke: Stroke,
        fill: Option<[u8; 4]>,
    },
    Text {
        pos: Point2,
        text: String,
        size: f32,
        color: [u8; 4],
    },
    /// Numbered step badge.
    Marker {
        n: u32,
        pos: Point2,
        color: [u8; 4],
    },
    Blur {
        rect: Rect,
    },
    Pixelate {
        rect: Rect,
    },
}

/// Shapes in paint order (last on top) with bounded undo and redo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub shapes: Vec<Shape>,
    history: history::History,
}
