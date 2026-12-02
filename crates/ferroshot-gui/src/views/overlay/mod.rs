//! The region overlay: one borderless, always-on-top window per monitor showing the dimmed desktop
//! snapshot. All windows share one `RegionSelector`; this module maps pointer and keys to it.

mod geometry;
mod input;
mod loupe;
mod paint;

use super::CONTENT_PADDING;
use super::selection::handle_cursor;
use crate::action::Action;
use crate::views::tiles::{self, Tile};
use egui::{
    Align2, Area, Context, CursorIcon, Frame, Id, Margin, Order, Rect, Sense, TextureOptions, Ui,
    ViewportBuilder, ViewportCommand, ViewportId, vec2,
};
use ferroshot_app::i18n::t;
use ferroshot_app::region::RegionSelector;
use ferroshot_core::capture::Capture;
use ferroshot_core::geometry::{Monitor, Point, Rect as PixelRect};
use input::{Outcome, Snapshot};
use std::collections::{HashMap, HashSet};

/// Where the pixels of a capture live and which part of the desktop they cover.
type CaptureIdentity = (usize, PixelRect);

/// What the overlay keeps between frames: the textures of the desktop snapshot per monitor, which
/// windows were focused and the density egui reported for each. It belongs to one capture; it
/// starts over when it is shown a different one.
#[derive(Default)]
pub struct OverlayViewState {
    capture: Option<CaptureIdentity>,
    textures: HashMap<u32, Vec<Tile>>,
    focused: HashSet<u32>,
    native_scales: HashMap<u32, f32>,
    #[cfg(test)]
    bounds: HashMap<u32, Rect>,
}

impl OverlayViewState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets everything of the capture shown before. The app also starts a new state whenever
    /// the selection starts or ends, which covers a new capture that reuses the old pixel buffer.
    fn follow(&mut self, desktop: &Capture) {
        let identity = (desktop.image.as_raw().as_ptr() as usize, desktop.origin);
        if self.capture != Some(identity) {
            *self = Self {
                capture: Some(identity),
                ..Self::default()
            };
        }
    }

    fn tiles(&mut self, ctx: &Context, monitor: &Monitor, desktop: &Capture) -> &[Tile] {
        self.textures
            .entry(monitor.id)
            .or_insert_with(|| upload(ctx, monitor, desktop))
    }

    /// Focus is requested once per window; asking again would steal it back from the user.
    fn first_frame(&mut self, monitor: &Monitor) -> bool {
        self.focused.insert(monitor.id)
    }

    fn window_scale(&self, monitor: &Monitor) -> f32 {
        let native = self.native_scales.get(&monitor.id).copied();
        geometry::pixels_per_point(native, monitor.scale)
    }
}

/// The part of the snapshot on `monitor`, tiled to fit the GPU; tile areas are in image pixels.
fn upload(ctx: &Context, monitor: &Monitor, desktop: &Capture) -> Vec<Tile> {
    let Some(area) = monitor.rect.intersect(&desktop.origin) else {
        return Vec::new();
    };
    let region = PixelRect::new(
        area.x - desktop.origin.x,
        area.y - desktop.origin.y,
        area.w,
        area.h,
    );
    let name = "region-overlay";
    tiles::upload(ctx, name, &desktop.image, &region, TextureOptions::NEAREST)
}

/// Shows the overlay windows for this frame and returns what the user decided.
pub fn show(
    ctx: &Context,
    selector: &mut RegionSelector,
    desktop: &Capture,
    state: &mut OverlayViewState,
) -> Vec<Action> {
    let mut actions = Vec::new();
    state.follow(desktop);
    for monitor in geometry::monitors_of(desktop) {
        let id = ViewportId::from_hash_of(("region-overlay", monitor.id));
        let window_scale = state.window_scale(&monitor);
        let raised =
            ctx.show_viewport_immediate(id, builder(&monitor, window_scale), |ui, _class| {
                window(ui, &monitor, selector, desktop, state)
            });
        actions.extend(raised);
    }
    actions
}

fn builder(monitor: &Monitor, pixels_per_point: f32) -> ViewportBuilder {
    let (position, size) = geometry::window_for(monitor, pixels_per_point);
    ViewportBuilder::default()
        .with_title(t("app.name"))
        .with_decorations(false)
        .with_always_on_top()
        .with_resizable(false)
        .with_taskbar(false)
        .with_position(position)
        .with_inner_size(size)
}

fn window(
    ui: &mut Ui,
    monitor: &Monitor,
    selector: &mut RegionSelector,
    desktop: &Capture,
    state: &mut OverlayViewState,
) -> Option<Action> {
    let ctx = ui.ctx().clone();
    if let Some(native) = ctx.input(|i| i.viewport().native_pixels_per_point) {
        state.native_scales.insert(monitor.id, native);
    }
    if state.first_frame(monitor) {
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
    if ctx.input(|i| i.viewport().close_requested()) {
        selector.cancel();
        return Some(Action::CancelRegion);
    }
    let bounds = ui.max_rect();
    ui.allocate_rect(bounds, Sense::click_and_drag());
    #[cfg(test)]
    state.bounds.insert(monitor.id, bounds);
    let ppp = ctx.pixels_per_point();
    paint_snapshot(ui, monitor, desktop, state, bounds);
    let hint = hint_panel(&ctx, monitor, selector);
    let snapshot = Snapshot::read(&ctx, &monitor.rect, bounds.min, Some(hint));
    let outcome = input::apply(selector, &snapshot);
    paint_selection(ui, monitor, selector, bounds, ppp);
    paint_loupe(ui, selector, desktop, &snapshot, bounds);
    ctx.set_cursor_icon(cursor(selector, snapshot.pointer));
    action_for(outcome)
}

fn action_for(outcome: Outcome) -> Option<Action> {
    match outcome {
        Outcome::Pending => None,
        Outcome::Confirmed(rect) => Some(Action::ConfirmRegion(rect)),
        Outcome::Cancelled => Some(Action::CancelRegion),
    }
}

fn paint_snapshot(
    ui: &Ui,
    monitor: &Monitor,
    desktop: &Capture,
    state: &mut OverlayViewState,
    bounds: Rect,
) {
    let ppp = ui.ctx().pixels_per_point();
    for tile in state.tiles(ui.ctx(), monitor, desktop) {
        let on_desktop = PixelRect::new(
            tile.area.x + desktop.origin.x,
            tile.area.y + desktop.origin.y,
            tile.area.w,
            tile.area.h,
        );
        let area = geometry::rect_to_window(&monitor.rect, &on_desktop, ppp)
            .translate(bounds.min.to_vec2());
        tile.paint(ui.painter(), area);
    }
}

fn paint_selection(ui: &Ui, monitor: &Monitor, selector: &RegionSelector, bounds: Rect, ppp: f32) {
    let scene = paint::Scene {
        painter: ui.painter(),
        bounds,
        monitor: monitor.rect,
        pixels_per_point: ppp,
        accent: ui.visuals().selection.stroke.color,
    };
    scene.paint(selector.rect());
}

fn paint_loupe(
    ui: &Ui,
    selector: &RegionSelector,
    desktop: &Capture,
    snapshot: &Snapshot,
    bounds: Rect,
) {
    let Some(cursor) = snapshot.pointer else {
        return;
    };
    let Some(pointer_at) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    let loupe = loupe::Loupe {
        capture: desktop,
        selector,
        bounds,
    };
    loupe.paint(ui.painter(), pointer_at, cursor);
}

/// The instructions at the top of the window; returns the area it covers.
fn hint_panel(ctx: &Context, monitor: &Monitor, selector: &mut RegionSelector) -> Rect {
    let offer_last = selector.rect().is_none() && selector.last().is_some();
    let area = Area::new(Id::unique(("region-hint", monitor.id)))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_TOP, vec2(0.0, f32::from(CONTENT_PADDING)));
    let shown = area.show(ctx, |ui| {
        Frame::popup(ui.style())
            .inner_margin(Margin::same(CONTENT_PADDING))
            .show(ui, |ui| {
                ui.label(t("region.hint"));
                if offer_last && ui.button(t("region.use_last")).clicked() {
                    selector.restore_last();
                }
            });
    });
    shown.response.rect
}

fn cursor(selector: &RegionSelector, pointer: Option<Point>) -> CursorIcon {
    let Some(pos) = pointer else {
        return CursorIcon::Crosshair;
    };
    if let Some(handle) = selector.handle_at(pos) {
        return handle_cursor(handle);
    }
    match selector.rect() {
        Some(rect) if rect.contains(pos) => CursorIcon::Move,
        _ => CursorIcon::Crosshair,
    }
}

#[cfg(test)]
mod tests;
