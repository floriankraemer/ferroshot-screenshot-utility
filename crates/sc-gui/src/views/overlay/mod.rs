//! The region overlay: one borderless, always-on-top window per monitor showing the dimmed desktop
//! snapshot. All windows share one `RegionSelector`; this module maps pointer and keys to it.

mod geometry;
mod input;
mod loupe;
mod paint;

use super::CONTENT_PADDING;
use super::selection::handle_cursor;
use crate::action::Action;
use egui::{
    Align2, Area, Color32, ColorImage, Context, CursorIcon, Frame, Id, Margin, Order, Rect, Sense,
    TextureHandle, TextureOptions, Ui, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2,
};
use input::{Outcome, Snapshot};
use sc_app::i18n::t;
use sc_app::region::RegionSelector;
use sc_core::capture::Capture;
use sc_core::geometry::{Monitor, Point, Rect as PixelRect};
use std::collections::HashMap;
use std::collections::HashSet;
use std::collections::hash_map::Entry;

struct MonitorTexture {
    handle: TextureHandle,
    area: PixelRect,
}

/// Textures of the desktop snapshot per monitor. Create a new one for every capture.
#[derive(Default)]
pub struct OverlayViewState {
    textures: HashMap<u32, MonitorTexture>,
    focused: HashSet<u32>,
    #[cfg(test)]
    bounds: HashMap<u32, Rect>,
}

impl OverlayViewState {
    pub fn new() -> Self {
        Self::default()
    }

    fn texture(
        &mut self,
        ctx: &Context,
        monitor: &Monitor,
        desktop: &Capture,
    ) -> Option<&MonitorTexture> {
        if let Entry::Vacant(slot) = self.textures.entry(monitor.id) {
            slot.insert(upload(ctx, monitor, desktop)?);
        }
        self.textures.get(&monitor.id)
    }

    /// Focus is requested once per window; asking again would steal it back from the user.
    fn first_frame(&mut self, monitor: &Monitor) -> bool {
        self.focused.insert(monitor.id)
    }
}

fn upload(ctx: &Context, monitor: &Monitor, desktop: &Capture) -> Option<MonitorTexture> {
    let area = monitor.rect.intersect(&desktop.origin)?;
    let (x, y) = (area.x - desktop.origin.x, area.y - desktop.origin.y);
    let part =
        image::imageops::crop_imm(&desktop.image, x as u32, y as u32, area.w, area.h).to_image();
    let size = [area.w as usize, area.h as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, part.as_raw());
    let handle = ctx.load_texture("region-overlay", image, TextureOptions::NEAREST);
    Some(MonitorTexture { handle, area })
}

/// Shows the overlay windows for this frame and returns what the user decided.
pub fn show(
    ctx: &Context,
    selector: &mut RegionSelector,
    desktop: &Capture,
    state: &mut OverlayViewState,
) -> Vec<Action> {
    let mut actions = Vec::new();
    for monitor in geometry::monitors_of(desktop) {
        let id = ViewportId::from_hash_of(("region-overlay", monitor.id));
        let raised = ctx.show_viewport_immediate(id, builder(&monitor), |ui, _class| {
            window(ui, &monitor, selector, desktop, state)
        });
        actions.extend(raised);
    }
    actions
}

fn builder(monitor: &Monitor) -> ViewportBuilder {
    let (position, size) = geometry::window_for(monitor);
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
    let Some(texture) = state.texture(ui.ctx(), monitor, desktop) else {
        return;
    };
    let area =
        geometry::rect_to_window(&monitor.rect, &texture.area, ppp).translate(bounds.min.to_vec2());
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter()
        .image(texture.handle.id(), area, uv, Color32::WHITE);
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
