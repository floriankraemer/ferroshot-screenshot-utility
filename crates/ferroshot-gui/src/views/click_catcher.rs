//! A transparent window over the screen that waits for a click, for captures that start on a mouse click.

use crate::action::Action;
use egui::{CentralPanel, Context, CursorIcon, Frame, Key, ViewportBuilder, ViewportId};

pub fn show(ctx: &Context) -> Vec<Action> {
    let builder = ViewportBuilder::default()
        .with_fullscreen(true)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top();
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("click-catcher"),
        builder,
        |ui, _| {
            ui.set_cursor_icon(CursorIcon::Crosshair);
            CentralPanel::default().frame(Frame::NONE).show(ui, |_| {});
            actions(ui)
        },
    )
}

fn actions(ui: &egui::Ui) -> Vec<Action> {
    let (clicked, escaped) =
        ui.input(|input| (input.pointer.any_released(), input.key_pressed(Key::Escape)));
    let mut actions = Vec::new();
    if escaped {
        actions.push(Action::Cancel);
    } else if clicked {
        actions.push(Action::Clicked);
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    #[test]
    fn a_click_ends_the_wait_and_escape_cancels_it() {
        let mut harness = Harness::new_ui_state(
            |ui, raised: &mut Vec<Action>| raised.extend(actions(ui)),
            Vec::new(),
        );
        let pos = egui::pos2(20.0, 20.0);
        harness.hover_at(pos);
        harness.run();
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        assert_eq!(harness.state(), &vec![Action::Clicked]);
        harness.state_mut().clear();
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(harness.state(), &vec![Action::Cancel]);
    }
}
