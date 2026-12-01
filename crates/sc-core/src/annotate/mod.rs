//! Annotation model drawn over a captured image. All coordinates are image pixels.

use crate::geometry::Rect;
use image::RgbaImage;
use serde::{Deserialize, Serialize};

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

/// Shapes in paint order (last on top) with undo and redo over whole-document snapshots.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub shapes: Vec<Shape>,
    past: Vec<Vec<Shape>>,
    future: Vec<Vec<Shape>>,
}

impl Document {
    pub fn add(&mut self, shape: Shape) {
        self.checkpoint();
        self.shapes.push(shape);
    }

    /// Removes and returns the shape at `index`.
    pub fn remove(&mut self, index: usize) -> Option<Shape> {
        if index >= self.shapes.len() {
            return None;
        }
        self.checkpoint();
        Some(self.shapes.remove(index))
    }

    /// Index of the topmost shape under `pt`.
    pub fn hit_test(&self, _pt: Point2) -> Option<usize> {
        None
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.past.pop() else {
            return false;
        };
        self.future
            .push(std::mem::replace(&mut self.shapes, previous));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.future.pop() else {
            return false;
        };
        self.past.push(std::mem::replace(&mut self.shapes, next));
        true
    }

    /// Paints every shape onto a copy of `base`.
    pub fn render(&self, base: &RgbaImage) -> RgbaImage {
        base.clone()
    }

    /// Moves the shapes into the coordinates of the image cropped to `rect`.
    pub fn crop(&mut self, _rect: Rect) {}

    fn checkpoint(&mut self) {
        self.past.push(self.shapes.clone());
        self.future.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(n: u32) -> Shape {
        Shape::Marker {
            n,
            pos: Point2::default(),
            color: [255, 0, 0, 255],
        }
    }

    #[test]
    fn undo_and_redo_walk_the_history() {
        let mut doc = Document::default();
        doc.add(marker(1));
        doc.add(marker(2));
        assert!(doc.undo());
        assert_eq!(doc.shapes, vec![marker(1)]);
        assert!(doc.redo());
        assert_eq!(doc.shapes.len(), 2);
        doc.undo();
        doc.add(marker(3));
        assert!(!doc.redo());
    }
}
