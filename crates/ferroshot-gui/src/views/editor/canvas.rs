//! The image area: zoom and pan, pointer gestures of the tools, keyboard, painting.

use super::EditorViewState;
use super::crop;
use super::paint;
use super::text_entry::{Outcome, TextEntry};
use super::viewport::Projection;
use crate::views::selection;
use egui::{
    CursorIcon, Key, PointerButton, Pos2, Response, Sense, Stroke, StrokeKind, Ui, Vec2, vec2,
};
use ferroshot_app::editor::{Editor, Tool};
use ferroshot_core::annotate::Point2;

pub fn show(ui: &mut Ui, editor: &mut Editor, state: &mut EditorViewState) {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let image = vec2(editor.base().width() as f32, editor.base().height() as f32);
    state.view.layout(image, rect.size());
    navigate(ui, &response, rect, state);
    state.view.layout(image, rect.size());
    let proj = state
        .view
        .projection(rect.min)
        .snapped(ui.pixels_per_point());
    state.remember(proj, rect.size());
    settle_text(ui, editor, state, &proj);
    interact(ui, &response, editor, state, &proj);
    keys(ui, editor, state);
    set_cursor(ui, &response, editor, state, &proj);
    paint(ui, rect, editor, state, &proj);
}

fn space_down(ui: &Ui) -> bool {
    ui.input(|i| i.key_down(Key::Space))
}

fn panning(ui: &Ui, response: &Response) -> bool {
    response.dragged_by(PointerButton::Middle)
        || (space_down(ui) && response.dragged_by(PointerButton::Primary))
}

fn navigate(ui: &Ui, response: &Response, rect: egui::Rect, state: &mut EditorViewState) {
    if response.hovered() {
        let (zoom, scroll, pointer) =
            ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos()));
        let anchor = pointer.map_or(rect.size() / 2.0, |p| p - rect.min);
        if zoom != 1.0 {
            state.view.zoom_by(zoom, anchor);
        } else if scroll != Vec2::ZERO {
            state.view.pan_by(scroll);
        }
    }
    if panning(ui, response) {
        state.view.pan_by(response.drag_delta());
    }
}

fn settle_text(ui: &Ui, editor: &mut Editor, state: &mut EditorViewState, proj: &Projection) {
    let Some(entry) = state.text.as_mut() else {
        return;
    };
    match entry.show(ui.ctx(), proj, editor) {
        Outcome::Editing => {}
        Outcome::Committed => {
            entry.commit(editor);
            state.text = None;
        }
        Outcome::Discarded => state.text = None,
    }
}

struct Pointer {
    pos: Pos2,
    pressed: bool,
    down: bool,
    released: bool,
}

fn pointer(ui: &Ui) -> Option<Pointer> {
    ui.input(|i| {
        Some(Pointer {
            pos: i.pointer.interact_pos()?,
            pressed: i.pointer.primary_pressed(),
            down: i.pointer.primary_down(),
            released: i.pointer.primary_released(),
        })
    })
}

fn interact(
    ui: &Ui,
    response: &Response,
    editor: &mut Editor,
    state: &mut EditorViewState,
    proj: &Projection,
) {
    let Some(pointer) = pointer(ui) else {
        return;
    };
    let at = proj.to_image(pointer.pos);
    if pointer.pressed && response.hovered() && !space_down(ui) {
        begin(editor, state, at, proj.zoom);
    }
    if editor.tool() == Tool::Text && response.clicked() {
        state.text = Some(TextEntry::new(at));
    }
    if pointer.down {
        update(editor, state, at);
    }
    if pointer.released {
        finish(editor, state, at);
    }
}

fn begin(editor: &mut Editor, state: &mut EditorViewState, at: Point2, zoom: f32) {
    match editor.tool() {
        Tool::Text => {}
        Tool::Crop if grab_crop(editor, state, at, zoom) => {}
        _ => editor.begin_drag(at),
    }
}

fn grab_crop(editor: &Editor, state: &mut EditorViewState, at: Point2, zoom: f32) -> bool {
    let Some(rect) = editor.pending_crop().filter(|r| crop::grabs(r, at, zoom)) else {
        return false;
    };
    let mut selector = crop::selector(rect, editor.base().dimensions());
    selector.press(crop::grab_point(&rect, at, zoom));
    state.crop = Some(selector);
    true
}

fn update(editor: &mut Editor, state: &mut EditorViewState, at: Point2) {
    editor.update_drag(at);
    let Some(selector) = state.crop.as_mut() else {
        return;
    };
    selector.drag_to(crop::pixel(at));
    if let Some(rect) = selector.rect() {
        editor.set_pending_crop(rect);
    }
}

fn finish(editor: &mut Editor, state: &mut EditorViewState, at: Point2) {
    if let Some(mut selector) = state.crop.take() {
        selector.release(crop::pixel(at));
        return;
    }
    let click_only = editor.tool() == Tool::Select && editor.move_offset() == (0.0, 0.0);
    if click_only {
        editor.cancel_drag();
        return;
    }
    editor.commit_drag();
}

fn keys(ui: &Ui, editor: &mut Editor, state: &mut EditorViewState) {
    if ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    let pressed = |key| ui.input(|i| i.key_pressed(key));
    if pressed(Key::Delete) || pressed(Key::Backspace) {
        editor.delete_selected();
    }
    if pressed(Key::Enter) {
        editor.apply_crop();
    }
    if pressed(Key::Escape) {
        abandon(editor, state);
    }
}

fn abandon(editor: &mut Editor, state: &mut EditorViewState) {
    state.crop = None;
    editor.cancel_drag();
    editor.cancel_crop();
    editor.select(None);
}

fn set_cursor(
    ui: &Ui,
    response: &Response,
    editor: &Editor,
    state: &EditorViewState,
    proj: &Projection,
) {
    if !response.hovered() && !response.dragged() {
        return;
    }
    let hover = ui.input(|i| i.pointer.hover_pos());
    let handle = hover
        .zip(editor.pending_crop())
        .and_then(|(p, rect)| crop::handle_at(&rect, proj.to_image(p), proj.zoom));
    ui.ctx()
        .set_cursor_icon(cursor(ui, response, editor.tool(), handle, state));
}

fn cursor(
    ui: &Ui,
    response: &Response,
    tool: Tool,
    handle: Option<ferroshot_app::region::Handle>,
    state: &EditorViewState,
) -> CursorIcon {
    if panning(ui, response) {
        return CursorIcon::Grabbing;
    }
    if space_down(ui) {
        return CursorIcon::Grab;
    }
    if let Some(handle) = handle.filter(|_| tool == Tool::Crop || state.crop.is_some()) {
        return selection::handle_cursor(handle);
    }
    match tool {
        Tool::Select => CursorIcon::Default,
        Tool::Text => CursorIcon::Text,
        _ => CursorIcon::Crosshair,
    }
}

fn paint(
    ui: &Ui,
    rect: egui::Rect,
    editor: &Editor,
    state: &mut EditorViewState,
    proj: &Projection,
) {
    let painter = ui.painter_at(rect);
    let accent = ui.visuals().selection.stroke.color;
    painter.rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);
    let image = state.image_area(proj, editor);
    for tile in state.textures.tiles(ui.ctx(), editor, proj.zoom) {
        tile.paint(&painter, proj.rect_to_screen(&tile.area));
    }
    painter.rect_stroke(
        image,
        0.0,
        Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
        StrokeKind::Outside,
    );
    if let Some(shape) = editor.preview() {
        paint::preview(&painter, proj, &shape);
    }
    paint::selection_frame(&painter, proj, editor, accent);
    if let Some(area) = editor.crop_preview() {
        paint::crop(&painter, proj, image, &area, accent);
    }
}
