//! Messages about what just happened, shown over the window. Clicking one that names a folder opens it.

use super::CONTENT_PADDING;
use egui::{Align2, Area, Context, Frame, Id, Label, Margin, Order, RichText, Sense, vec2};
use ferroshot_app::workflow::{Level, Notice};
use std::path::PathBuf;

const INFO_SECS: f64 = 4.0;
const ERROR_SECS: f64 = 8.0;

struct Toast {
    notice: Notice,
    until: f64,
}

#[derive(Default)]
pub struct Toasts {
    items: Vec<Toast>,
}

impl Toasts {
    pub fn push(&mut self, notice: Notice, now: f64) {
        let lifetime = match notice.level {
            Level::Info => INFO_SECS,
            Level::Error => ERROR_SECS,
        };
        self.items.push(Toast {
            notice,
            until: now + lifetime,
        });
    }

    fn prune(&mut self, now: f64) {
        self.items.retain(|toast| toast.until > now);
    }

    /// Draws the toasts in the lower right corner. Returns the folder of a toast that was clicked.
    pub fn show(&mut self, ctx: &Context) -> Option<PathBuf> {
        let now = ctx.input(|input| input.time);
        self.prune(now);
        let next_expiry = self.items.iter().map(|toast| toast.until).reduce(f64::min);
        let next_expiry = next_expiry?;
        ctx.request_repaint_after_secs((next_expiry - now).max(0.0) as f32);
        let mut clicked = None;
        Area::new(Id::unique("toasts"))
            .order(Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-8.0, -8.0))
            .show(ctx, |ui| {
                clicked = self
                    .items
                    .iter()
                    .enumerate()
                    .find_map(|(index, toast)| show_one(ui, toast).then_some(index));
            });
        let index = clicked?;
        let toast = self.items.remove(index);
        toast.notice.folder
    }
}

/// True when the toast was clicked.
fn show_one(ui: &mut egui::Ui, toast: &Toast) -> bool {
    let error = toast.notice.level == Level::Error;
    let color = if error {
        ui.visuals().error_fg_color
    } else {
        ui.visuals().text_color()
    };
    let text = RichText::new(&toast.notice.text).color(color);
    let frame = Frame::popup(ui.style()).inner_margin(Margin::same(CONTENT_PADDING));
    frame
        .show(ui, |ui| ui.add(Label::new(text).sense(Sense::click())))
        .inner
        .clicked()
}

#[cfg(test)]
mod tests;
