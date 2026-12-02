//! What the user did in one frame, in desktop pixels, and what it does to the selection.

use super::geometry;
use egui::{Context, Key, Modifiers, PointerButton, Rect};
use ferroshot_app::region::{Nudge, RegionSelector};
use ferroshot_core::geometry::{Point, Rect as PixelRect};

const COARSE_STEP: i32 = 10;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub pointer: Option<Point>,
    pub pressed: bool,
    pub down: bool,
    pub released: bool,
    pub double_click: bool,
    pub confirm_key: bool,
    pub escape: bool,
    pub arrow: Option<Arrow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arrow {
    pub dx: i32,
    pub dy: i32,
    pub mode: Nudge,
    pub step: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pending,
    Confirmed(PixelRect),
    Cancelled,
}

const ARROWS: [(Key, i32, i32); 4] = [
    (Key::ArrowLeft, -1, 0),
    (Key::ArrowRight, 1, 0),
    (Key::ArrowUp, 0, -1),
    (Key::ArrowDown, 0, 1),
];

/// Arrows move the selection, with shift they resize it, with ctrl they take ten pixels at a time.
pub fn arrow_for(key: Key, modifiers: Modifiers) -> Option<Arrow> {
    let (_, dx, dy) = ARROWS.into_iter().find(|(k, ..)| *k == key)?;
    Some(Arrow {
        dx,
        dy,
        mode: if modifiers.shift {
            Nudge::Resize
        } else {
            Nudge::Move
        },
        step: if modifiers.ctrl { COARSE_STEP } else { 1 },
    })
}

impl Snapshot {
    /// Reads this frame's input of one overlay window. Presses inside `ignore` (the hint panel) are
    /// not meant for the selection.
    pub fn read(
        ctx: &Context,
        monitor: &PixelRect,
        origin: egui::Pos2,
        ignore: Option<Rect>,
    ) -> Self {
        let ppp = ctx.pixels_per_point();
        ctx.input(|i| {
            let pos = i.pointer.interact_pos();
            let over_ignored = pos.zip(ignore).is_some_and(|(p, r)| r.contains(p));
            let arrow = ARROWS
                .into_iter()
                .find(|(key, ..)| i.key_pressed(*key))
                .and_then(|(key, ..)| arrow_for(key, i.modifiers));
            Self {
                pointer: pos.map(|p| geometry::to_desktop(monitor, p - origin.to_vec2(), ppp)),
                pressed: i.pointer.primary_pressed() && !over_ignored,
                down: i.pointer.primary_down(),
                released: i.pointer.primary_released(),
                double_click: i.pointer.button_double_clicked(PointerButton::Primary)
                    && !over_ignored,
                confirm_key: i.key_pressed(Key::Enter) || i.key_pressed(Key::Space),
                escape: i.key_pressed(Key::Escape),
                arrow,
            }
        })
    }
}

/// Applies one frame of input to the selection.
pub fn apply(selector: &mut RegionSelector, s: &Snapshot) -> Outcome {
    if s.escape {
        selector.cancel();
        return Outcome::Cancelled;
    }
    if let Some(arrow) = s.arrow {
        selector.nudge(arrow.dx * arrow.step, arrow.dy * arrow.step, arrow.mode);
    }
    if s.confirm_key || s.double_click {
        return confirmed(selector.confirm());
    }
    confirmed(pointer(selector, s))
}

fn confirmed(rect: Option<PixelRect>) -> Outcome {
    rect.map_or(Outcome::Pending, Outcome::Confirmed)
}

fn pointer(selector: &mut RegionSelector, s: &Snapshot) -> Option<PixelRect> {
    let pos = s.pointer?;
    if s.pressed {
        selector.press(pos);
    }
    if s.down && selector.is_dragging() {
        selector.drag_to(pos);
    }
    if s.released {
        return selector.release(pos);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: PixelRect = PixelRect::new(-100, 0, 1100, 600);

    fn at(x: i32, y: i32) -> Option<Point> {
        Some(Point { x, y })
    }

    fn frame(selector: &mut RegionSelector, s: Snapshot) -> Outcome {
        apply(selector, &s)
    }

    fn selected() -> RegionSelector {
        let mut selector = RegionSelector::new(DESKTOP);
        for s in [
            Snapshot {
                pointer: at(100, 100),
                pressed: true,
                down: true,
                ..Snapshot::default()
            },
            Snapshot {
                pointer: at(300, 250),
                down: true,
                ..Snapshot::default()
            },
            Snapshot {
                pointer: at(300, 250),
                released: true,
                ..Snapshot::default()
            },
        ] {
            frame(&mut selector, s);
        }
        selector
    }

    #[test]
    fn a_drag_creates_the_selection_across_the_negative_origin() {
        let mut selector = RegionSelector::new(DESKTOP);
        frame(
            &mut selector,
            Snapshot {
                pointer: at(-50, 10),
                pressed: true,
                down: true,
                ..Snapshot::default()
            },
        );
        frame(
            &mut selector,
            Snapshot {
                pointer: at(150, 90),
                down: true,
                ..Snapshot::default()
            },
        );
        assert_eq!(selector.rect(), Some(PixelRect::new(-50, 10, 200, 80)));
    }

    #[test]
    fn enter_and_space_confirm_a_selection() {
        let mut selector = selected();
        let outcome = frame(
            &mut selector,
            Snapshot {
                confirm_key: true,
                ..Snapshot::default()
            },
        );
        assert_eq!(
            outcome,
            Outcome::Confirmed(PixelRect::new(100, 100, 200, 150))
        );
    }

    #[test]
    fn confirming_without_a_selection_does_nothing() {
        let mut selector = RegionSelector::new(DESKTOP);
        let outcome = frame(
            &mut selector,
            Snapshot {
                confirm_key: true,
                ..Snapshot::default()
            },
        );
        assert_eq!(outcome, Outcome::Pending);
    }

    #[test]
    fn a_double_click_confirms() {
        let mut selector = selected();
        let outcome = frame(
            &mut selector,
            Snapshot {
                pointer: at(150, 150),
                double_click: true,
                ..Snapshot::default()
            },
        );
        assert!(matches!(outcome, Outcome::Confirmed(_)));
    }

    #[test]
    fn escape_cancels_and_clears_the_selection() {
        let mut selector = selected();
        let outcome = frame(
            &mut selector,
            Snapshot {
                escape: true,
                ..Snapshot::default()
            },
        );
        assert_eq!(outcome, Outcome::Cancelled);
        assert_eq!(selector.rect(), None);
    }

    #[test]
    fn releasing_confirms_when_accept_on_click_is_set() {
        let mut selector = RegionSelector::new(DESKTOP);
        selector.set_accept_on_click(true);
        frame(
            &mut selector,
            Snapshot {
                pointer: at(10, 10),
                pressed: true,
                down: true,
                ..Snapshot::default()
            },
        );
        let outcome = frame(
            &mut selector,
            Snapshot {
                pointer: at(60, 40),
                released: true,
                ..Snapshot::default()
            },
        );
        assert_eq!(outcome, Outcome::Confirmed(PixelRect::new(10, 10, 50, 30)));
    }

    #[test]
    fn arrows_move_shift_resizes_and_ctrl_takes_big_steps() {
        let mut selector = selected();
        let right = arrow_for(Key::ArrowRight, Modifiers::NONE);
        frame(
            &mut selector,
            Snapshot {
                arrow: right,
                ..Snapshot::default()
            },
        );
        assert_eq!(selector.rect(), Some(PixelRect::new(101, 100, 200, 150)));
        let grow = arrow_for(
            Key::ArrowDown,
            Modifiers {
                shift: true,
                ctrl: true,
                ..Modifiers::NONE
            },
        );
        frame(
            &mut selector,
            Snapshot {
                arrow: grow,
                ..Snapshot::default()
            },
        );
        assert_eq!(selector.rect(), Some(PixelRect::new(101, 100, 200, 160)));
    }

    #[test]
    fn only_arrow_keys_nudge() {
        assert_eq!(arrow_for(Key::A, Modifiers::NONE), None);
    }

    #[test]
    fn a_pointer_that_is_up_does_not_drag() {
        let mut selector = selected();
        let before = selector.rect();
        frame(
            &mut selector,
            Snapshot {
                pointer: at(500, 500),
                ..Snapshot::default()
            },
        );
        assert_eq!(selector.rect(), before);
    }
}
