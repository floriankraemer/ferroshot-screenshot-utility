//! Pure geometry of the interactive region overlay. Coordinates are virtual desktop pixels.

use ferroshot_core::geometry::{Point, Rect};

/// Distance in pixels from a handle's center at which it counts as grabbed.
pub const HANDLE_RADIUS: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    NorthWest,
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
}

impl Handle {
    /// Corners come first so they win over the edge handles of a small rectangle.
    pub const ALL: [Handle; 8] = [
        Self::NorthWest,
        Self::NorthEast,
        Self::SouthEast,
        Self::SouthWest,
        Self::North,
        Self::East,
        Self::South,
        Self::West,
    ];

    fn moves_left(self) -> bool {
        matches!(self, Self::NorthWest | Self::West | Self::SouthWest)
    }

    fn moves_right(self) -> bool {
        matches!(self, Self::NorthEast | Self::East | Self::SouthEast)
    }

    fn moves_top(self) -> bool {
        matches!(self, Self::NorthWest | Self::North | Self::NorthEast)
    }

    fn moves_bottom(self) -> bool {
        matches!(self, Self::SouthWest | Self::South | Self::SouthEast)
    }

    /// Where the handle sits on `rect`.
    pub fn position(self, rect: &Rect) -> Point {
        let (left, top) = (i64::from(rect.x), i64::from(rect.y));
        let x = match (self.moves_left(), self.moves_right()) {
            (true, _) => left,
            (_, true) => rect.right(),
            _ => left + i64::from(rect.w) / 2,
        };
        let y = match (self.moves_top(), self.moves_bottom()) {
            (true, _) => top,
            (_, true) => rect.bottom(),
            _ => top + i64::from(rect.h) / 2,
        };
        Point {
            x: x as i32,
            y: y as i32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gesture {
    Create { anchor: Point },
    Resize { handle: Handle, start: Rect },
    Move { grab: Point },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nudge {
    Move,
    Resize,
}

#[derive(Debug)]
pub struct RegionSelector {
    desktop: Rect,
    rect: Option<Rect>,
    gesture: Option<Gesture>,
    last: Option<Rect>,
    accept_on_click: bool,
}

impl RegionSelector {
    pub fn new(desktop: Rect) -> Self {
        Self {
            desktop,
            rect: None,
            gesture: None,
            last: None,
            accept_on_click: false,
        }
    }

    /// Remembers a region from an earlier selection so it can be offered again.
    pub fn with_last(mut self, last: Option<Rect>) -> Self {
        self.last = last;
        self
    }

    /// Releasing the pointer confirms the selection without a second click or Enter.
    pub fn set_accept_on_click(&mut self, on: bool) {
        self.accept_on_click = on;
    }

    pub fn rect(&self) -> Option<Rect> {
        self.rect
    }

    pub fn last(&self) -> Option<Rect> {
        self.last
    }

    pub fn is_dragging(&self) -> bool {
        self.gesture.is_some()
    }

    pub fn handle_at(&self, pos: Point) -> Option<Handle> {
        let rect = self.rect?;
        Handle::ALL.into_iter().find(|handle| {
            let at = handle.position(&rect);
            (at.x - pos.x).abs() <= HANDLE_RADIUS && (at.y - pos.y).abs() <= HANDLE_RADIUS
        })
    }

    /// Grabs a handle, else the body of the selection, else starts a new selection.
    pub fn press(&mut self, pos: Point) {
        let pos = self.clamp_point(pos);
        self.gesture = Some(self.gesture_at(pos));
        if matches!(self.gesture, Some(Gesture::Create { .. })) {
            self.rect = None;
        }
    }

    fn gesture_at(&self, pos: Point) -> Gesture {
        let Some(rect) = self.rect else {
            return Gesture::Create { anchor: pos };
        };
        if let Some(handle) = self.handle_at(pos) {
            return Gesture::Resize {
                handle,
                start: rect,
            };
        }
        if rect.contains(pos) {
            let grab = Point {
                x: pos.x - rect.x,
                y: pos.y - rect.y,
            };
            return Gesture::Move { grab };
        }
        Gesture::Create { anchor: pos }
    }

    pub fn drag_to(&mut self, pos: Point) {
        let (Some(gesture), pos) = (self.gesture, self.clamp_point(pos)) else {
            return;
        };
        self.rect = match gesture {
            Gesture::Create { anchor } => Some(Rect::from_corners(anchor, pos)),
            Gesture::Resize { handle, start } => Some(resized(start, handle, pos)),
            Gesture::Move { grab } => self.rect.map(|r| self.moved_to(r, pos, grab)),
        };
    }

    /// Ends the gesture. With accept-on-click the selection is confirmed and returned.
    pub fn release(&mut self, pos: Point) -> Option<Rect> {
        self.gesture?;
        self.drag_to(pos);
        self.gesture = None;
        if self.accept_on_click {
            return self.confirm();
        }
        None
    }

    /// Confirms a non-empty selection and remembers it as the last region.
    pub fn confirm(&mut self) -> Option<Rect> {
        let rect = self.rect.filter(|r| !r.is_empty())?;
        self.last = Some(rect);
        self.gesture = None;
        Some(rect)
    }

    pub fn cancel(&mut self) {
        self.rect = None;
        self.gesture = None;
    }

    /// Selects the remembered region again, limited to the desktop.
    pub fn restore_last(&mut self) -> bool {
        let clamped = self.last.and_then(|r| r.intersect(&self.desktop));
        self.rect = clamped;
        clamped.is_some()
    }

    /// Keyboard adjustment by whole pixels: move the selection or grow its right and bottom edges.
    pub fn nudge(&mut self, dx: i32, dy: i32, mode: Nudge) {
        let Some(rect) = self.rect else {
            return;
        };
        self.rect = Some(match mode {
            Nudge::Move => self.shifted(rect, dx, dy),
            Nudge::Resize => self.resized_by(rect, dx, dy),
        });
    }

    fn shifted(&self, rect: Rect, dx: i32, dy: i32) -> Rect {
        let target = Point {
            x: rect.x.saturating_add(dx),
            y: rect.y.saturating_add(dy),
        };
        self.moved_to(rect, target, Point::default())
    }

    fn resized_by(&self, rect: Rect, dw: i32, dh: i32) -> Rect {
        let corner = Point {
            x: (rect.right() + i64::from(dw)).clamp(i64::from(rect.x) + 1, i64::from(i32::MAX))
                as i32,
            y: (rect.bottom() + i64::from(dh)).clamp(i64::from(rect.y) + 1, i64::from(i32::MAX))
                as i32,
        };
        Rect::from_corners(
            Point {
                x: rect.x,
                y: rect.y,
            },
            self.clamp_point(corner),
        )
    }

    /// Places `rect` so that its grabbed point is at `pos`, keeping it inside the desktop.
    fn moved_to(&self, rect: Rect, pos: Point, grab: Point) -> Rect {
        let fit = |origin: i64, size: u32, lo: i32, span: u32| {
            let max = (i64::from(lo) + i64::from(span) - i64::from(size)).max(i64::from(lo));
            origin.clamp(i64::from(lo), max) as i32
        };
        let d = &self.desktop;
        Rect::new(
            fit(i64::from(pos.x) - i64::from(grab.x), rect.w, d.x, d.w),
            fit(i64::from(pos.y) - i64::from(grab.y), rect.h, d.y, d.h),
            rect.w,
            rect.h,
        )
    }

    fn clamp_point(&self, p: Point) -> Point {
        let d = &self.desktop;
        Point {
            x: i64::from(p.x).clamp(i64::from(d.x), d.right()) as i32,
            y: i64::from(p.y).clamp(i64::from(d.y), d.bottom()) as i32,
        }
    }

    /// The square of desktop pixels the magnifier shows around `cursor`, kept inside the desktop.
    pub fn magnifier_source(&self, cursor: Point, side: u32) -> Rect {
        let d = &self.desktop;
        let side = side.min(d.w).min(d.h);
        let origin = |c: i32, lo: i32, span: u32| {
            let max = i64::from(lo) + i64::from(span - side);
            (i64::from(c) - i64::from(side / 2)).clamp(i64::from(lo), max) as i32
        };
        Rect::new(
            origin(cursor.x, d.x, d.w),
            origin(cursor.y, d.y, d.h),
            side,
            side,
        )
    }
}

fn resized(start: Rect, handle: Handle, pos: Point) -> Rect {
    let left = if handle.moves_left() { pos.x } else { start.x };
    let top = if handle.moves_top() { pos.y } else { start.y };
    let right = if handle.moves_right() {
        i64::from(pos.x)
    } else {
        start.right()
    };
    let bottom = if handle.moves_bottom() {
        i64::from(pos.y)
    } else {
        start.bottom()
    };
    Rect::from_corners(
        Point { x: left, y: top },
        Point {
            x: right as i32,
            y: bottom as i32,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: Rect = Rect::new(-100, 0, 1100, 600);

    fn p(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    fn selector_with(rect: Rect) -> RegionSelector {
        let mut s = RegionSelector::new(DESKTOP);
        s.press(p(rect.x, rect.y));
        s.release(p(rect.right() as i32, rect.bottom() as i32));
        s
    }

    #[test]
    fn dragging_in_any_direction_creates_a_normalized_rect() {
        let mut s = RegionSelector::new(DESKTOP);
        s.press(p(200, 150));
        s.drag_to(p(120, 90));
        assert_eq!(s.rect(), Some(Rect::new(120, 90, 80, 60)));
        assert!(s.is_dragging());
        assert_eq!(s.release(p(120, 90)), None);
        assert!(!s.is_dragging());
    }

    #[test]
    fn the_rect_is_clamped_to_the_desktop() {
        let mut s = RegionSelector::new(DESKTOP);
        s.press(p(900, 500));
        s.drag_to(p(5000, 5000));
        assert_eq!(s.rect(), Some(Rect::new(900, 500, 100, 100)));
        s.press(p(-500, -10));
        s.drag_to(p(-50, 20));
        assert_eq!(s.rect(), Some(Rect::new(-100, 0, 50, 20)));
    }

    #[test]
    fn all_eight_handles_resize_the_matching_edges() {
        let start = Rect::new(100, 100, 200, 100);
        let cases = [
            (Handle::NorthWest, p(90, 80), Rect::new(90, 80, 210, 120)),
            (Handle::North, p(150, 80), Rect::new(100, 80, 200, 120)),
            (Handle::NorthEast, p(320, 80), Rect::new(100, 80, 220, 120)),
            (Handle::East, p(320, 150), Rect::new(100, 100, 220, 100)),
            (
                Handle::SouthEast,
                p(320, 230),
                Rect::new(100, 100, 220, 130),
            ),
            (Handle::South, p(150, 230), Rect::new(100, 100, 200, 130)),
            (Handle::SouthWest, p(90, 230), Rect::new(90, 100, 210, 130)),
            (Handle::West, p(90, 150), Rect::new(90, 100, 210, 100)),
        ];
        for (handle, to, expected) in cases {
            let mut s = selector_with(start);
            s.press(handle.position(&start));
            s.drag_to(to);
            assert_eq!(s.rect(), Some(expected), "{handle:?}");
        }
    }

    #[test]
    fn dragging_a_handle_across_the_opposite_edge_flips_the_rect() {
        let start = Rect::new(100, 100, 200, 100);
        let mut s = selector_with(start);
        s.press(p(300, 150));
        s.drag_to(p(40, 150));
        assert_eq!(s.rect(), Some(Rect::new(40, 100, 60, 100)));
    }

    #[test]
    fn corner_handles_win_over_edge_handles_on_small_rects() {
        let s = selector_with(Rect::new(100, 100, 10, 10));
        assert_eq!(s.handle_at(p(105, 100)), Some(Handle::NorthWest));
        assert_eq!(s.handle_at(p(400, 400)), None);
    }

    #[test]
    fn pressing_inside_moves_and_keeps_the_rect_on_the_desktop() {
        let mut s = selector_with(Rect::new(100, 100, 200, 100));
        s.press(p(200, 150));
        s.drag_to(p(260, 170));
        assert_eq!(s.rect(), Some(Rect::new(160, 120, 200, 100)));
        s.drag_to(p(5000, 5000));
        assert_eq!(s.rect(), Some(Rect::new(800, 500, 200, 100)));
        s.drag_to(p(-5000, -5000));
        assert_eq!(s.rect(), Some(Rect::new(-100, 0, 200, 100)));
    }

    #[test]
    fn pressing_outside_starts_a_new_selection() {
        let mut s = selector_with(Rect::new(100, 100, 50, 50));
        s.press(p(400, 400));
        assert_eq!(s.rect(), None);
        s.drag_to(p(450, 430));
        assert_eq!(s.rect(), Some(Rect::new(400, 400, 50, 30)));
    }

    #[test]
    fn confirm_needs_an_area_and_is_remembered() {
        let mut s = RegionSelector::new(DESKTOP);
        assert_eq!(s.confirm(), None);
        s.press(p(10, 10));
        s.release(p(10, 10));
        assert_eq!(s.confirm(), None);
        let mut s = selector_with(Rect::new(10, 10, 30, 20));
        assert_eq!(s.confirm(), Some(Rect::new(10, 10, 30, 20)));
        assert_eq!(s.last(), Some(Rect::new(10, 10, 30, 20)));
    }

    #[test]
    fn cancel_clears_but_keeps_the_last_region() {
        let mut s = selector_with(Rect::new(10, 10, 30, 20));
        s.confirm();
        s.cancel();
        assert_eq!(s.rect(), None);
        assert!(s.restore_last());
        assert_eq!(s.rect(), Some(Rect::new(10, 10, 30, 20)));
    }

    #[test]
    fn restoring_a_remembered_region_limits_it_to_the_desktop() {
        let mut s = RegionSelector::new(DESKTOP).with_last(Some(Rect::new(900, 500, 400, 400)));
        assert!(s.restore_last());
        assert_eq!(s.rect(), Some(Rect::new(900, 500, 100, 100)));
        let mut gone = RegionSelector::new(DESKTOP).with_last(Some(Rect::new(5000, 0, 10, 10)));
        assert!(!gone.restore_last());
    }

    #[test]
    fn accept_on_click_confirms_on_release() {
        let mut s = RegionSelector::new(DESKTOP);
        s.set_accept_on_click(true);
        s.press(p(10, 10));
        s.drag_to(p(60, 40));
        assert_eq!(s.release(p(60, 40)), Some(Rect::new(10, 10, 50, 30)));
        let mut empty = RegionSelector::new(DESKTOP);
        empty.set_accept_on_click(true);
        empty.press(p(10, 10));
        assert_eq!(empty.release(p(10, 10)), None);
    }

    #[test]
    fn nudge_moves_or_resizes_inside_the_desktop() {
        let mut s = selector_with(Rect::new(100, 100, 50, 50));
        s.nudge(10, -5, Nudge::Move);
        assert_eq!(s.rect(), Some(Rect::new(110, 95, 50, 50)));
        s.nudge(-1000, -1000, Nudge::Move);
        assert_eq!(s.rect(), Some(Rect::new(-100, 0, 50, 50)));
        s.nudge(5, 5, Nudge::Resize);
        assert_eq!(s.rect(), Some(Rect::new(-100, 0, 55, 55)));
        s.nudge(-1000, -1000, Nudge::Resize);
        assert_eq!(s.rect(), Some(Rect::new(-100, 0, 1, 1)));
        RegionSelector::new(DESKTOP).nudge(1, 1, Nudge::Move);
    }

    #[test]
    fn magnifier_follows_the_cursor_and_stays_inside_the_desktop() {
        let s = RegionSelector::new(DESKTOP);
        assert_eq!(
            s.magnifier_source(p(300, 300), 20),
            Rect::new(290, 290, 20, 20)
        );
        assert_eq!(
            s.magnifier_source(p(-100, 0), 20),
            Rect::new(-100, 0, 20, 20)
        );
        assert_eq!(
            s.magnifier_source(p(1000, 600), 20),
            Rect::new(980, 580, 20, 20)
        );
        assert_eq!(
            s.magnifier_source(p(0, 0), 5000),
            Rect::new(-100, 0, 600, 600)
        );
    }
}
