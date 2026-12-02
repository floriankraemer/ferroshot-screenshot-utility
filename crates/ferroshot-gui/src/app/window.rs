//! Whether the main window is shown, as the user wants it and as the capture flow allows it.

use egui::{Context, ViewportCommand};
use ferroshot_app::workflow::Progress;

pub struct Window {
    /// The user wants it on screen; a capture in progress hides it regardless.
    shown: bool,
    /// What the operating system was last told.
    applied: bool,
    quitting: bool,
}

impl Window {
    pub fn new(shown: bool) -> Self {
        Self {
            shown,
            applied: shown,
            quitting: false,
        }
    }

    pub fn show(&mut self) {
        self.shown = true;
    }

    pub fn hide(&mut self) {
        self.shown = false;
    }

    pub fn toggle(&mut self) {
        self.shown = !self.shown;
    }

    pub fn is_visible(&self) -> bool {
        self.applied
    }

    pub fn wants_to_be_shown(&self) -> bool {
        self.shown
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting
    }

    pub fn quit(&mut self, ctx: &Context) {
        self.quitting = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// Tells the operating system when the wanted visibility changed.
    pub fn sync(&mut self, ctx: &Context, progress: Progress) {
        let want = self.shown && progress == Progress::Idle;
        if want == self.applied {
            return;
        }
        self.applied = want;
        ctx.send_viewport_cmd(ViewportCommand::Visible(want));
        if want {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }
}

/// The windows a capture in progress draws itself need egui to run although the main window is hidden.
pub fn needs_paint_while_hidden(progress: Progress) -> bool {
    matches!(progress, Progress::Selecting | Progress::WaitingForClick)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capture_in_progress_hides_the_window_and_the_end_brings_it_back() {
        let ctx = Context::default();
        let mut window = Window::new(true);
        window.sync(&ctx, Progress::Settling);
        assert!(!window.is_visible());
        assert!(window.wants_to_be_shown());
        window.sync(&ctx, Progress::Idle);
        assert!(window.is_visible());
    }

    #[test]
    fn a_window_the_user_hid_stays_hidden_after_the_capture() {
        let ctx = Context::default();
        let mut window = Window::new(false);
        window.sync(&ctx, Progress::Capturing);
        window.sync(&ctx, Progress::Idle);
        assert!(!window.is_visible());
        window.toggle();
        window.sync(&ctx, Progress::Idle);
        assert!(window.is_visible());
    }

    #[test]
    fn only_the_overlay_phases_need_painting_while_hidden() {
        assert!(needs_paint_while_hidden(Progress::Selecting));
        assert!(needs_paint_while_hidden(Progress::WaitingForClick));
        assert!(!needs_paint_while_hidden(Progress::Settling));
        assert!(!needs_paint_while_hidden(Progress::Idle));
    }
}
