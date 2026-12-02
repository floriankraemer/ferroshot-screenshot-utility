//! Bounded undo and redo over whole-shape-list snapshots.

use super::Shape;
use std::collections::VecDeque;

const MAX_DEPTH: usize = 100;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    past: VecDeque<Vec<Shape>>,
    future: Vec<Vec<Shape>>,
}

impl History {
    /// Stores the state before an edit and invalidates redo.
    pub fn record(&mut self, shapes: &[Shape]) {
        if self.past.len() == MAX_DEPTH {
            self.past.pop_front();
        }
        self.past.push_back(shapes.to_vec());
        self.future.clear();
    }

    pub fn undo(&mut self, shapes: &mut Vec<Shape>) -> bool {
        let Some(previous) = self.past.pop_back() else {
            return false;
        };
        self.future.push(std::mem::replace(shapes, previous));
        true
    }

    pub fn redo(&mut self, shapes: &mut Vec<Shape>) -> bool {
        let Some(next) = self.future.pop() else {
            return false;
        };
        self.past.push_back(std::mem::replace(shapes, next));
        true
    }

    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::Point2;

    fn marker(n: u32) -> Shape {
        Shape::Marker {
            n,
            pos: Point2::default(),
            color: [0; 4],
        }
    }

    #[test]
    fn depth_is_bounded_to_the_newest_snapshots() {
        let mut history = History::default();
        let mut shapes = Vec::new();
        for n in 0..(MAX_DEPTH as u32 + 20) {
            history.record(&shapes);
            shapes.push(marker(n));
        }
        let mut undone = 0;
        while history.undo(&mut shapes) {
            undone += 1;
        }
        assert_eq!(undone, MAX_DEPTH);
        assert_eq!(shapes.len(), 20);
    }

    #[test]
    fn record_discards_redo() {
        let mut history = History::default();
        let mut shapes = vec![marker(1)];
        history.record(&[]);
        assert!(history.undo(&mut shapes));
        assert!(history.can_redo());
        history.record(&shapes);
        assert!(!history.can_redo());
    }
}
