//! Annotation editor model: current tool and style, shape drag, selection, undo and crop.

mod drag;
mod tool;

use drag::Drag;
use ferroshot_core::annotate::{Document, Point2, Shape, translate};
use ferroshot_core::geometry::Rect;
use image::{RgbaImage, imageops};
use std::sync::atomic::{AtomicU64, Ordering};
pub use tool::{Style, Tool};

/// What a finished drag did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Commit {
    Added,
    Moved,
    /// The crop rectangle waits in [`Editor::pending_crop`] until [`Editor::apply_crop`].
    CropPending,
}

struct Retained {
    image: RgbaImage,
    offset: (i32, i32),
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub struct Editor {
    id: u64,
    base: RgbaImage,
    document: Document,
    tool: Tool,
    style: Style,
    drag: Option<Drag>,
    selection: Option<usize>,
    pending_crop: Option<Rect>,
    original: Option<Retained>,
    revision: u64,
}

impl Editor {
    pub fn new(base: RgbaImage) -> Self {
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            base,
            document: Document::default(),
            tool: Tool::Select,
            style: Style::default(),
            drag: None,
            selection: None,
            pending_crop: None,
            original: None,
            revision: 0,
        }
    }

    /// Unique among all editors of the process, so a view can tell this editor from the next one.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Changes whenever the rendered image (base or annotations) changes, so a view can cache it.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn touch(&mut self) {
        self.revision += 1;
    }

    pub fn base(&self) -> &RgbaImage {
        &self.base
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn set_tool(&mut self, tool: Tool) {
        self.cancel_drag();
        self.tool = tool;
        if tool != Tool::Select {
            self.selection = None;
        }
    }

    pub fn style(&self) -> &Style {
        &self.style
    }

    pub fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    pub fn selection(&self) -> Option<usize> {
        self.selection
    }

    pub fn select(&mut self, index: Option<usize>) {
        self.selection = index.filter(|i| *i < self.document.shapes.len());
    }

    pub fn delete_selected(&mut self) -> bool {
        let Some(index) = self.selection.take() else {
            return false;
        };
        let removed = self.document.remove(index).is_some();
        if removed {
            self.touch();
        }
        removed
    }

    pub fn undo(&mut self) -> bool {
        let changed = self.document.undo();
        self.changed_if(changed)
    }

    pub fn redo(&mut self) -> bool {
        let changed = self.document.redo();
        self.changed_if(changed)
    }

    fn changed_if(&mut self, changed: bool) -> bool {
        self.keep_selection_valid();
        if changed {
            self.touch();
        }
        changed
    }

    fn keep_selection_valid(&mut self) {
        self.select(self.selection);
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Starts the gesture of the current tool at `pos`. A marker is placed at once; text goes through [`Editor::add_text`].
    pub fn begin_drag(&mut self, pos: Point2) {
        self.cancel_drag();
        match self.tool {
            Tool::Select => self.begin_select(pos),
            Tool::Marker => self.place_marker(pos),
            Tool::Text => {}
            tool => self.drag = Some(Drag::draw(tool, pos)),
        }
    }

    fn begin_select(&mut self, pos: Point2) {
        self.selection = self.document.hit_test(pos);
        self.drag = self.selection.map(|index| Drag::moving(index, pos));
    }

    fn place_marker(&mut self, pos: Point2) {
        let n = self.document.next_marker_number();
        self.document.add(Shape::Marker {
            n,
            pos,
            color: self.style.color,
        });
        self.selection = None;
        self.touch();
    }

    pub fn update_drag(&mut self, pos: Point2) {
        if let Some(drag) = self.drag.as_mut() {
            drag.update(pos);
        }
    }

    pub fn cancel_drag(&mut self) {
        self.drag = None;
    }

    pub fn commit_drag(&mut self) -> Option<Commit> {
        let drag = self.drag.take()?;
        match drag {
            Drag::Move { index, .. } => self.commit_move(index, drag.offset()),
            draw => self.commit_draw(&draw),
        }
    }

    fn commit_move(&mut self, index: usize, (dx, dy): (f32, f32)) -> Option<Commit> {
        let moved = self.document.move_shape(index, dx, dy);
        self.touch();
        moved.then_some(Commit::Moved)
    }

    fn commit_draw(&mut self, draw: &Drag) -> Option<Commit> {
        if self.tool == Tool::Crop {
            self.pending_crop = Some(draw.rect()?);
            return Some(Commit::CropPending);
        }
        let shape = draw.shape(self.tool, &self.style)?;
        self.document.add(shape);
        self.touch();
        self.selection = Some(self.document.shapes.len() - 1);
        Some(Commit::Added)
    }

    /// The shape being drawn, for a live preview.
    pub fn preview(&self) -> Option<Shape> {
        self.drag.as_ref()?.shape(self.tool, &self.style)
    }

    /// How far the dragged selection has moved so far; the shape itself moves on commit.
    pub fn move_offset(&self) -> (f32, f32) {
        self.drag.as_ref().map_or((0.0, 0.0), Drag::offset)
    }

    /// The crop rectangle to draw: the one being dragged, else the one waiting for confirmation.
    pub fn crop_preview(&self) -> Option<Rect> {
        let dragged = self.drag.as_ref().filter(|_| self.tool == Tool::Crop);
        dragged.and_then(Drag::rect).or(self.pending_crop)
    }

    pub fn add_text(&mut self, pos: Point2, text: &str) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        self.document.add(Shape::Text {
            pos,
            text: text.to_owned(),
            size: self.style.text_size,
            color: self.style.color,
        });
        self.touch();
        self.selection = Some(self.document.shapes.len() - 1);
        true
    }

    pub fn pending_crop(&self) -> Option<Rect> {
        self.pending_crop
    }

    /// Replaces the waiting crop rectangle, e.g. after its handles were dragged. Limited to the image.
    pub fn set_pending_crop(&mut self, rect: Rect) {
        self.pending_crop = self.clamp_to_image(rect);
    }

    pub fn cancel_crop(&mut self) {
        self.pending_crop = None;
    }

    /// Crops to the pending rectangle (limited to the image) and keeps the uncropped image for [`Editor::revert_crop`].
    pub fn apply_crop(&mut self) -> bool {
        let Some(rect) = self
            .pending_crop
            .take()
            .and_then(|r| self.clamp_to_image(r))
        else {
            return false;
        };
        let retained = self.original.get_or_insert_with(|| Retained {
            image: self.base.clone(),
            offset: (0, 0),
        });
        retained.offset = (retained.offset.0 + rect.x, retained.offset.1 + rect.y);
        self.base =
            imageops::crop_imm(&self.base, rect.x as u32, rect.y as u32, rect.w, rect.h).to_image();
        self.document.crop(rect);
        self.selection = None;
        self.touch();
        true
    }

    fn clamp_to_image(&self, rect: Rect) -> Option<Rect> {
        let image = Rect::new(0, 0, self.base.width(), self.base.height());
        rect.intersect(&image)
    }

    pub fn is_cropped(&self) -> bool {
        self.original.is_some()
    }

    /// The image before the first crop.
    pub fn original(&self) -> Option<&RgbaImage> {
        self.original.as_ref().map(|r| &r.image)
    }

    /// Restores the uncropped image. Annotations that were cut off by the crop are gone; the rest move back.
    pub fn revert_crop(&mut self) -> bool {
        let Some(retained) = self.original.take() else {
            return false;
        };
        let (dx, dy) = (retained.offset.0 as f32, retained.offset.1 as f32);
        let mut shapes = std::mem::take(&mut self.document.shapes);
        shapes.iter_mut().for_each(|s| translate(s, dx, dy));
        self.document = Document::default();
        self.document.shapes = shapes;
        self.base = retained.image;
        self.selection = None;
        self.touch();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn editor() -> Editor {
        Editor::new(RgbaImage::from_pixel(100, 80, Rgba([10, 20, 30, 255])))
    }

    fn at(x: f32, y: f32) -> Point2 {
        Point2 { x, y }
    }

    #[test]
    fn every_editor_has_its_own_id() {
        let (first, second) = (editor(), editor());
        assert_ne!(first.id(), second.id());
        assert_eq!(first.revision(), second.revision());
    }

    fn drag_with(editor: &mut Editor, tool: Tool, from: Point2, to: Point2) -> Option<Commit> {
        editor.set_tool(tool);
        editor.begin_drag(from);
        editor.update_drag(to);
        editor.commit_drag()
    }

    #[test]
    fn dragging_a_rectangle_adds_a_shape_with_the_current_style() {
        let mut editor = editor();
        editor.style_mut().color = [1, 2, 3, 255];
        editor.style_mut().fill = Some([9, 9, 9, 255]);
        editor.style_mut().width = 6.0;
        let commit = drag_with(&mut editor, Tool::Rect, at(30.0, 40.0), at(10.0, 5.0));
        assert_eq!(commit, Some(Commit::Added));
        let Shape::Rect { rect, stroke, fill } = &editor.document().shapes[0] else {
            panic!("expected a rect");
        };
        assert_eq!(*rect, Rect::new(10, 5, 20, 35));
        assert_eq!((stroke.color, stroke.width), ([1, 2, 3, 255], 6.0));
        assert_eq!(*fill, Some([9, 9, 9, 255]));
        assert_eq!(editor.selection(), Some(0));
    }

    #[test]
    fn a_zero_size_drag_adds_nothing() {
        let mut editor = editor();
        for tool in [Tool::Rect, Tool::Line, Tool::Pen, Tool::Blur] {
            assert_eq!(
                drag_with(&mut editor, tool, at(5.0, 5.0), at(5.0, 5.0)),
                None
            );
        }
        assert!(editor.document().shapes.is_empty());
    }

    #[test]
    fn the_pen_collects_every_point_and_previews_while_dragging() {
        let mut editor = editor();
        editor.set_tool(Tool::Pen);
        editor.begin_drag(at(1.0, 1.0));
        editor.update_drag(at(2.0, 3.0));
        editor.update_drag(at(4.0, 4.0));
        assert!(matches!(editor.preview(), Some(Shape::Pen { points, .. }) if points.len() == 3));
        editor.commit_drag();
        assert!(
            matches!(&editor.document().shapes[0], Shape::Pen { points, .. } if points.len() == 3)
        );
        assert!(editor.preview().is_none());
    }

    #[test]
    fn cancel_drops_the_gesture() {
        let mut editor = editor();
        editor.set_tool(Tool::Arrow);
        editor.begin_drag(at(1.0, 1.0));
        editor.update_drag(at(9.0, 9.0));
        editor.cancel_drag();
        assert_eq!(editor.commit_drag(), None);
        assert!(editor.document().shapes.is_empty());
    }

    #[test]
    fn markers_count_up_and_text_ignores_blank_input() {
        let mut editor = editor();
        editor.set_tool(Tool::Marker);
        editor.begin_drag(at(5.0, 5.0));
        editor.begin_drag(at(9.0, 9.0));
        assert!(matches!(
            editor.document().shapes[1],
            Shape::Marker { n: 2, .. }
        ));
        editor.set_tool(Tool::Text);
        assert!(!editor.add_text(at(1.0, 1.0), "  "));
        assert!(editor.add_text(at(1.0, 1.0), "hi"));
        assert_eq!(editor.document().shapes.len(), 3);
    }

    #[test]
    fn select_picks_the_shape_under_the_pointer_and_moves_it_in_one_undo_step() {
        let mut editor = editor();
        drag_with(&mut editor, Tool::Rect, at(10.0, 10.0), at(30.0, 30.0));
        editor.set_tool(Tool::Select);
        editor.begin_drag(at(10.0, 20.0));
        assert_eq!(editor.selection(), Some(0));
        editor.update_drag(at(15.0, 22.0));
        editor.update_drag(at(20.0, 30.0));
        assert_eq!(editor.move_offset(), (10.0, 10.0));
        assert_eq!(editor.commit_drag(), Some(Commit::Moved));
        let Shape::Rect { rect, .. } = &editor.document().shapes[0] else {
            panic!("expected a rect");
        };
        assert_eq!((rect.x, rect.y), (20, 20));
        assert!(editor.undo());
        let Shape::Rect { rect, .. } = &editor.document().shapes[0] else {
            panic!("expected a rect");
        };
        assert_eq!((rect.x, rect.y), (10, 10));
    }

    #[test]
    fn selecting_empty_space_clears_the_selection() {
        let mut editor = editor();
        drag_with(&mut editor, Tool::Rect, at(10.0, 10.0), at(30.0, 30.0));
        editor.set_tool(Tool::Select);
        editor.begin_drag(at(80.0, 70.0));
        assert_eq!(editor.selection(), None);
        assert_eq!(editor.commit_drag(), None);
    }

    #[test]
    fn delete_undo_and_redo_delegate_to_the_document() {
        let mut editor = editor();
        drag_with(&mut editor, Tool::Ellipse, at(1.0, 1.0), at(9.0, 9.0));
        assert!(editor.delete_selected());
        assert!(editor.document().shapes.is_empty());
        assert!(!editor.delete_selected());
        assert!(editor.undo());
        assert_eq!(editor.document().shapes.len(), 1);
        assert!(editor.redo());
        assert!(editor.document().shapes.is_empty());
    }

    #[test]
    fn crop_waits_for_confirmation_then_keeps_the_original() {
        let mut editor = editor();
        drag_with(&mut editor, Tool::Rect, at(40.0, 40.0), at(60.0, 60.0));
        let commit = drag_with(&mut editor, Tool::Crop, at(30.0, 30.0), at(130.0, 70.0));
        assert_eq!(commit, Some(Commit::CropPending));
        assert_eq!(editor.crop_preview(), Some(Rect::new(30, 30, 100, 40)));
        assert_eq!(editor.base().dimensions(), (100, 80));
        assert!(editor.apply_crop());
        assert_eq!(editor.base().dimensions(), (70, 40));
        assert_eq!(editor.original().unwrap().dimensions(), (100, 80));
        let Shape::Rect { rect, .. } = &editor.document().shapes[0] else {
            panic!("expected a rect");
        };
        assert_eq!((rect.x, rect.y), (10, 10));
        assert!(!editor.apply_crop());
    }

    #[test]
    fn reverting_restores_the_image_and_moves_shapes_back_across_stacked_crops() {
        let mut editor = editor();
        drag_with(&mut editor, Tool::Rect, at(40.0, 40.0), at(60.0, 60.0));
        for (from, to) in [
            (at(10.0, 10.0), at(90.0, 70.0)),
            (at(5.0, 5.0), at(50.0, 40.0)),
        ] {
            drag_with(&mut editor, Tool::Crop, from, to);
            assert!(editor.apply_crop());
        }
        assert_eq!(editor.base().dimensions(), (45, 35));
        assert!(editor.revert_crop());
        assert_eq!(editor.base().dimensions(), (100, 80));
        assert!(!editor.is_cropped());
        let Shape::Rect { rect, .. } = &editor.document().shapes[0] else {
            panic!("expected a rect");
        };
        assert_eq!((rect.x, rect.y), (40, 40));
        assert!(!editor.revert_crop());
    }

    #[test]
    fn cancelling_a_pending_crop_forgets_it() {
        let mut editor = editor();
        drag_with(&mut editor, Tool::Crop, at(0.0, 0.0), at(10.0, 10.0));
        editor.cancel_crop();
        assert_eq!(editor.crop_preview(), None);
        assert!(!editor.apply_crop());
    }

    #[test]
    fn the_revision_changes_with_every_edit_of_the_image() {
        let mut editor = editor();
        let start = editor.revision();
        drag_with(&mut editor, Tool::Rect, at(10.0, 10.0), at(30.0, 30.0));
        let drawn = editor.revision();
        assert_ne!(drawn, start);
        assert!(editor.undo());
        assert_ne!(editor.revision(), drawn);
        let undone = editor.revision();
        assert!(!editor.undo());
        assert_eq!(editor.revision(), undone);
    }

    #[test]
    fn the_revision_ignores_style_tool_and_selection_changes() {
        let mut editor = editor();
        let start = editor.revision();
        editor.style_mut().width = 9.0;
        editor.set_tool(Tool::Pen);
        editor.select(None);
        assert_eq!(editor.revision(), start);
    }

    #[test]
    fn a_pending_crop_can_be_replaced_and_is_limited_to_the_image() {
        let mut editor = editor();
        editor.set_pending_crop(Rect::new(-10, -10, 60, 500));
        assert_eq!(editor.pending_crop(), Some(Rect::new(0, 0, 50, 80)));
        editor.set_pending_crop(Rect::new(500, 500, 10, 10));
        assert_eq!(editor.pending_crop(), None);
    }
}
