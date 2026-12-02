use super::*;
use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use image::{Rgba, RgbaImage};
use sc_app::i18n::t;

struct Fixture {
    selector: RegionSelector,
    desktop: Capture,
    state: OverlayViewState,
    actions: Vec<Action>,
}

fn monitor(rect: PixelRect, scale: f32) -> Monitor {
    Monitor {
        id: 7,
        name: String::new(),
        rect,
        scale,
        primary: true,
    }
}

fn harness(rect: PixelRect, scale: f32, last: Option<PixelRect>) -> Harness<'static, Fixture> {
    let desktop = Capture {
        image: RgbaImage::from_pixel(rect.w, rect.h, Rgba([10, 120, 200, 255])),
        origin: rect,
        monitors: vec![monitor(rect, scale)],
    };
    let fixture = Fixture {
        selector: RegionSelector::new(rect).with_last(last),
        desktop,
        state: OverlayViewState::new(),
        actions: Vec::new(),
    };
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .with_pixels_per_point(scale)
        .build_ui_state(
            |ui, f: &mut Fixture| {
                let ctx = ui.ctx().clone();
                let raised = show(&ctx, &mut f.selector, &f.desktop, &mut f.state);
                f.actions.extend(raised);
            },
            fixture,
        );
    harness.run_steps(3);
    harness
}

fn window_point(harness: &Harness<'_, Fixture>, x: f32, y: f32) -> Pos2 {
    harness.state().state.bounds[&7].min + egui::vec2(x, y)
}

fn press(harness: &mut Harness<'_, Fixture>, pos: Pos2, pressed: bool) {
    harness.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(2);
}

fn drag(harness: &mut Harness<'_, Fixture>, from: Pos2, to: Pos2) {
    harness.hover_at(from);
    harness.run_steps(2);
    press(harness, from, true);
    harness.hover_at(to);
    harness.run_steps(2);
    press(harness, to, false);
}

#[test]
fn dragging_selects_desktop_pixels_on_a_monitor_with_a_negative_origin() {
    let mut harness = harness(PixelRect::new(-300, 40, 600, 400), 1.0, None);
    let (from, to) = (
        window_point(&harness, 20.0, 30.0),
        window_point(&harness, 220.0, 130.0),
    );
    drag(&mut harness, from, to);
    assert_eq!(
        harness.state().selector.rect(),
        Some(PixelRect::new(-280, 70, 200, 100))
    );
}

#[test]
fn on_a_hidpi_monitor_points_are_scaled_to_physical_pixels() {
    let mut harness = harness(PixelRect::new(0, 0, 1200, 800), 2.0, None);
    let (from, to) = (
        window_point(&harness, 10.0, 10.0),
        window_point(&harness, 60.0, 40.0),
    );
    drag(&mut harness, from, to);
    assert_eq!(
        harness.state().selector.rect(),
        Some(PixelRect::new(20, 20, 100, 60))
    );
}

#[test]
fn enter_confirms_the_selection_and_raises_it() {
    let mut harness = harness(PixelRect::new(0, 0, 600, 400), 1.0, None);
    let (from, to) = (
        window_point(&harness, 50.0, 50.0),
        window_point(&harness, 150.0, 120.0),
    );
    drag(&mut harness, from, to);
    harness.key_press(Key::Enter);
    harness.run_steps(2);
    assert_eq!(
        harness.state().actions,
        vec![Action::ConfirmRegion(PixelRect::new(50, 50, 100, 70))]
    );
}

#[test]
fn escape_cancels() {
    let mut harness = harness(PixelRect::new(0, 0, 600, 400), 1.0, None);
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert_eq!(harness.state().actions, vec![Action::CancelRegion]);
}

#[test]
fn the_last_region_is_offered_until_something_is_selected() {
    let last = PixelRect::new(30, 30, 100, 80);
    let mut harness = harness(PixelRect::new(0, 0, 600, 400), 1.0, Some(last));
    harness.get_by_label(t("region.use_last")).click();
    harness.run_steps(3);
    assert_eq!(harness.state().selector.rect(), Some(last));
    assert!(harness.query_by_label(t("region.use_last")).is_none());
}

#[test]
fn without_a_remembered_region_there_is_no_offer() {
    let harness = harness(PixelRect::new(0, 0, 600, 400), 1.0, None);
    assert!(harness.query_by_label(t("region.use_last")).is_none());
    assert!(harness.query_by_label(t("region.hint")).is_some());
}

#[test]
fn the_cursor_shows_what_a_press_would_do() {
    let mut selector = RegionSelector::new(PixelRect::new(0, 0, 600, 400));
    selector.press(Point { x: 100, y: 100 });
    selector.release(Point { x: 300, y: 250 });
    let at = |x, y| Some(Point { x, y });
    assert_eq!(cursor(&selector, at(100, 100)), CursorIcon::ResizeNwSe);
    assert_eq!(cursor(&selector, at(200, 170)), CursorIcon::Move);
    assert_eq!(cursor(&selector, at(500, 350)), CursorIcon::Crosshair);
    assert_eq!(cursor(&selector, None), CursorIcon::Crosshair);
}
