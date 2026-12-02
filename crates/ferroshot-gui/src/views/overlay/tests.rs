use super::*;
use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ferroshot_app::i18n::t;
use image::{Rgba, RgbaImage};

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
        title: None,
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

fn desktop_of(rect: PixelRect, shade: u8) -> Capture {
    Capture {
        image: RgbaImage::from_pixel(rect.w, rect.h, Rgba([shade, 0, 0, 255])),
        origin: rect,
        monitors: vec![monitor(rect, 1.0)],
        title: None,
    }
}

fn texture_ids(
    state: &mut OverlayViewState,
    ctx: &Context,
    desktop: &Capture,
) -> Vec<egui::TextureId> {
    let monitor = desktop.monitors[0].clone();
    state
        .tiles(ctx, &monitor, desktop)
        .iter()
        .map(Tile::texture_id)
        .collect()
}

#[test]
fn a_new_capture_gets_its_own_textures_and_its_own_focus() {
    let ctx = Context::default();
    let rect = PixelRect::new(0, 0, 40, 30);
    let (first, second) = (desktop_of(rect, 10), desktop_of(rect, 200));
    let mut state = OverlayViewState::new();
    state.follow(&first);
    let before = texture_ids(&mut state, &ctx, &first);
    assert!(state.first_frame(&first.monitors[0]));
    assert!(!state.first_frame(&first.monitors[0]));
    state.follow(&first);
    assert_eq!(texture_ids(&mut state, &ctx, &first), before);
    state.follow(&second);
    assert_ne!(texture_ids(&mut state, &ctx, &second), before);
    assert!(state.first_frame(&second.monitors[0]));
}

fn run_pass(ctx: &Context, raw: egui::RawInput) {
    ctx.run_ui(raw, |_| {}).textures_delta.clear();
}

#[test]
fn a_snapshot_wider_than_the_texture_limit_is_uploaded_in_tiles() {
    let ctx = Context::default();
    let raw = egui::RawInput {
        max_texture_side: Some(1024),
        ..Default::default()
    };
    run_pass(&ctx, raw);
    let desktop = desktop_of(PixelRect::new(-120, 0, 2500, 40), 50);
    let mut state = OverlayViewState::new();
    state.follow(&desktop);
    let monitor = desktop.monitors[0].clone();
    let tiles = state.tiles(&ctx, &monitor, &desktop);
    let widths: Vec<u32> = tiles.iter().map(|t| t.area.w).collect();
    assert_eq!(widths, vec![1024, 1024, 452]);
    run_pass(&ctx, egui::RawInput::default());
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
