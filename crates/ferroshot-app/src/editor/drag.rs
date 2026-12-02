use super::tool::{Style, Tool};
use ferroshot_core::annotate::{Point2, Shape, Stroke};
use ferroshot_core::geometry::{Point, Rect};

/// A pointer gesture in progress. `trail` is only kept for freehand tools.
pub(super) enum Drag {
    Draw {
        start: Point2,
        end: Point2,
        trail: Vec<Point2>,
    },
    Move {
        index: usize,
        start: Point2,
        current: Point2,
    },
}

impl Drag {
    pub(super) fn draw(tool: Tool, start: Point2) -> Self {
        let freehand = matches!(tool, Tool::Pen | Tool::Highlighter);
        Self::Draw {
            start,
            end: start,
            trail: if freehand { vec![start] } else { Vec::new() },
        }
    }

    pub(super) fn moving(index: usize, start: Point2) -> Self {
        Self::Move {
            index,
            start,
            current: start,
        }
    }

    pub(super) fn update(&mut self, pos: Point2) {
        match self {
            Self::Draw { end, trail, .. } => {
                *end = pos;
                if !trail.is_empty() && trail.last() != Some(&pos) {
                    trail.push(pos);
                }
            }
            Self::Move { current, .. } => *current = pos,
        }
    }

    pub(super) fn offset(&self) -> (f32, f32) {
        match self {
            Self::Move { start, current, .. } => (current.x - start.x, current.y - start.y),
            Self::Draw { .. } => (0.0, 0.0),
        }
    }

    /// The dragged area in whole pixels; `None` while it has no area.
    pub(super) fn rect(&self) -> Option<Rect> {
        let Self::Draw { start, end, .. } = self else {
            return None;
        };
        let corner = |p: Point2| Point {
            x: p.x.round() as i32,
            y: p.y.round() as i32,
        };
        let rect = Rect::from_corners(corner(*start), corner(*end));
        (!rect.is_empty()).then_some(rect)
    }

    pub(super) fn shape(&self, tool: Tool, style: &Style) -> Option<Shape> {
        let Self::Draw { start, end, trail } = self else {
            return None;
        };
        let stroke = Stroke {
            color: style.color,
            width: style.width,
        };
        match tool {
            Tool::Pen | Tool::Highlighter => freehand(tool, trail, stroke),
            Tool::Line | Tool::Arrow => segment(tool, *start, *end, stroke),
            Tool::Rect | Tool::Ellipse | Tool::Blur | Tool::Pixelate => {
                area(tool, self.rect()?, stroke, style.fill)
            }
            _ => None,
        }
    }
}

fn freehand(tool: Tool, points: &[Point2], stroke: Stroke) -> Option<Shape> {
    if points.len() < 2 {
        return None;
    }
    let points = points.to_vec();
    Some(if tool == Tool::Pen {
        Shape::Pen { points, stroke }
    } else {
        Shape::Highlighter { points, stroke }
    })
}

fn segment(tool: Tool, from: Point2, to: Point2, stroke: Stroke) -> Option<Shape> {
    if from == to {
        return None;
    }
    Some(if tool == Tool::Line {
        Shape::Line { from, to, stroke }
    } else {
        Shape::Arrow { from, to, stroke }
    })
}

fn area(tool: Tool, rect: Rect, stroke: Stroke, fill: Option<[u8; 4]>) -> Option<Shape> {
    match tool {
        Tool::Rect => Some(Shape::Rect { rect, stroke, fill }),
        Tool::Ellipse => Some(Shape::Ellipse { rect, stroke, fill }),
        Tool::Blur => Some(Shape::Blur { rect }),
        Tool::Pixelate => Some(Shape::Pixelate { rect }),
        _ => None,
    }
}
