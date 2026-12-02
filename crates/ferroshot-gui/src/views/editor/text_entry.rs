//! Inline text entry placed at the image point the text tool was clicked.

use super::viewport::Projection;
use egui::{Area, Color32, Context, FontId, Id, Key, Margin, Order, TextEdit};
use ferroshot_app::editor::Editor;
use ferroshot_core::annotate::Point2;

const TEXT_WIDTH: f32 = 240.0;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Editing,
    Committed,
    Discarded,
}

pub struct TextEntry {
    pos: Point2,
    text: String,
    focused: bool,
}

impl TextEntry {
    pub fn new(pos: Point2) -> Self {
        Self {
            pos,
            text: String::new(),
            focused: false,
        }
    }

    pub fn show(&mut self, ctx: &Context, proj: &Projection, editor: &Editor) -> Outcome {
        let style = editor.style();
        let [r, g, b, a] = style.color;
        let font = FontId::proportional(style.text_size * proj.zoom);
        let area = Area::new(Id::unique("editor-text-entry"))
            .order(Order::Foreground)
            .fixed_pos(proj.to_screen(self.pos));
        let response = area
            .show(ctx, |ui| {
                ui.add(
                    TextEdit::singleline(&mut self.text)
                        .font(font)
                        .text_color(Color32::from_rgba_unmultiplied(r, g, b, a))
                        .frame(egui::Frame::NONE)
                        .margin(Margin::ZERO)
                        .desired_width(TEXT_WIDTH),
                )
            })
            .inner;
        self.settle(ctx, &response)
    }

    fn settle(&mut self, ctx: &Context, response: &egui::Response) -> Outcome {
        if !self.focused {
            response.request_focus();
            self.focused = true;
            return Outcome::Editing;
        }
        if !response.lost_focus() {
            return Outcome::Editing;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            return Outcome::Discarded;
        }
        Outcome::Committed
    }

    /// Adds the typed text to the document; blank text adds nothing.
    pub fn commit(&self, editor: &mut Editor) -> bool {
        editor.add_text(self.pos, &self.text)
    }

    #[cfg(test)]
    pub fn type_text(&mut self, text: &str) {
        self.text = text.to_owned();
    }
}
