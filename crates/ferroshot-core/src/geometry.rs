use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub w: u32,
    pub h: u32,
}

/// Pixel rectangle. Origin may be negative (monitors left of or above the primary one), size cannot:
/// build a rectangle from two arbitrary drag corners with [`Rect::from_corners`], which normalizes them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_corners(a: Point, b: Point) -> Self {
        Self {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            w: a.x.abs_diff(b.x),
            h: a.y.abs_diff(b.y),
        }
    }

    pub fn size(&self) -> Size {
        Size {
            w: self.w,
            h: self.h,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// Exclusive right edge.
    pub fn right(&self) -> i64 {
        i64::from(self.x) + i64::from(self.w)
    }

    /// Exclusive bottom edge.
    pub fn bottom(&self) -> i64 {
        i64::from(self.y) + i64::from(self.h)
    }

    pub fn contains(&self, p: Point) -> bool {
        (i64::from(self.x)..self.right()).contains(&i64::from(p.x))
            && (i64::from(self.y)..self.bottom()).contains(&i64::from(p.y))
    }

    /// `None` when the rectangles share no pixel.
    pub fn intersect(&self, other: &Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= i64::from(x) || bottom <= i64::from(y) {
            return None;
        }
        Some(Rect::new(
            x,
            y,
            (right - i64::from(x)) as u32,
            (bottom - i64::from(y)) as u32,
        ))
    }

    /// Smallest rectangle covering both. An empty rectangle contributes nothing.
    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Rect::new(
            x,
            y,
            (right - i64::from(x)) as u32,
            (bottom - i64::from(y)) as u32,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Monitor {
    pub id: u32,
    pub name: String,
    /// Position and size in the virtual desktop, in physical pixels.
    pub rect: Rect,
    pub scale: f32,
    pub primary: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_corners_normalizes_any_drag_direction() {
        let r = Rect::from_corners(Point { x: 10, y: 8 }, Point { x: 2, y: 20 });
        assert_eq!(r, Rect::new(2, 8, 8, 12));
    }

    #[test]
    fn intersect_is_none_for_touching_edges() {
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(a.intersect(&Rect::new(10, 0, 5, 5)), None);
        assert_eq!(
            a.intersect(&Rect::new(5, 5, 10, 10)),
            Some(Rect::new(5, 5, 5, 5))
        );
    }

    #[test]
    fn union_covers_negative_origins_and_ignores_empty() {
        let a = Rect::new(-10, 0, 10, 10);
        assert_eq!(a.union(&Rect::new(0, 5, 20, 10)), Rect::new(-10, 0, 30, 15));
        assert_eq!(a.union(&Rect::default()), a);
    }

    #[test]
    fn contains_excludes_the_far_edges() {
        let r = Rect::new(0, 0, 2, 2);
        assert!(r.contains(Point { x: 1, y: 1 }));
        assert!(!r.contains(Point { x: 2, y: 1 }));
    }
}
