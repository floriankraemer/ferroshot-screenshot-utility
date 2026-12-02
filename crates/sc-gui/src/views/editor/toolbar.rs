//! Tool buttons, history, zoom and the options of the current tool.

use super::EditorViewState;
use super::icons::Icon;
use crate::action::Action;
use egui::{Color32, Slider, Ui, color_picker};
use sc_app::editor::{Editor, Tool};
use sc_app::i18n::{t, tr};

/// Which style controls matter for a tool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub color: bool,
    pub width: bool,
    pub fill: bool,
    pub text_size: bool,
    pub crop: bool,
}

pub fn options_for(tool: Tool) -> Options {
    let none = Options::default();
    match tool {
        Tool::Select | Tool::Blur | Tool::Pixelate => none,
        Tool::Pen | Tool::Highlighter | Tool::Line | Tool::Arrow => Options {
            color: true,
            width: true,
            ..none
        },
        Tool::Rect | Tool::Ellipse => Options {
            color: true,
            width: true,
            fill: true,
            ..none
        },
        Tool::Text => Options {
            color: true,
            text_size: true,
            ..none
        },
        Tool::Marker => Options {
            color: true,
            ..none
        },
        Tool::Crop => Options { crop: true, ..none },
    }
}

pub fn show(ui: &mut Ui, editor: &mut Editor, state: &mut EditorViewState) -> Vec<Action> {
    let mut actions = Vec::new();
    ui.horizontal_wrapped(|ui| {
        history(ui, editor, state, &mut actions);
        ui.separator();
        tools(ui, editor, state);
        ui.separator();
        zoom(ui, state);
    });
    ui.horizontal_wrapped(|ui| options(ui, editor, state));
    actions
}

fn history(ui: &mut Ui, editor: &Editor, state: &EditorViewState, actions: &mut Vec<Action>) {
    let doc = editor.document();
    let buttons = [
        (Icon::Undo, "cmd.undo", doc.can_undo(), Action::Undo),
        (Icon::Redo, "cmd.redo", doc.can_redo(), Action::Redo),
    ];
    for (icon, key, enabled, action) in buttons {
        let clicked = ui
            .add_enabled_ui(enabled, |ui| {
                state.icons.button(ui, icon, false, t(key)).clicked()
            })
            .inner;
        if clicked {
            actions.push(action);
        }
    }
}

fn tools(ui: &mut Ui, editor: &mut Editor, state: &EditorViewState) {
    for tool in Tool::ALL {
        let selected = editor.tool() == tool;
        let label = t(tool.label_key());
        if state
            .icons
            .button(ui, Icon::of(tool), selected, label)
            .clicked()
        {
            editor.set_tool(tool);
        }
    }
}

fn zoom(ui: &mut Ui, state: &mut EditorViewState) {
    let anchor = state.canvas_size() / 2.0;
    if state
        .icons
        .button(ui, Icon::ZoomOut, false, t("editor.zoom_out"))
        .clicked()
    {
        state.view.step(false, anchor);
    }
    let percent = (state.view.zoom() * 100.0).round().to_string();
    ui.label(tr("editor.zoom_percent", &[("n", &percent)]));
    if state
        .icons
        .button(ui, Icon::ZoomIn, false, t("editor.zoom_in"))
        .clicked()
    {
        state.view.step(true, anchor);
    }
    if state
        .icons
        .button(ui, Icon::Fit, state.view.is_fit(), t("editor.zoom_fit"))
        .clicked()
    {
        state.view.fit_window();
    }
    let actual = ui.button(tr("editor.zoom_percent", &[("n", "100")]));
    if actual.on_hover_text(t("editor.zoom_actual")).clicked() {
        state.view.zoom_to(1.0, anchor);
    }
}

fn options(ui: &mut Ui, editor: &mut Editor, state: &EditorViewState) {
    let wanted = options_for(editor.tool());
    if wanted.color {
        color(ui, editor);
    }
    if wanted.width {
        let width = &mut editor.style_mut().width;
        ui.add(Slider::new(width, 1.0..=24.0).text(t("editor.width")));
    }
    if wanted.fill {
        fill(ui, editor);
    }
    if wanted.text_size {
        let size = &mut editor.style_mut().text_size;
        ui.add(Slider::new(size, 8.0..=96.0).text(t("editor.text_size")));
    }
    if wanted.crop || editor.pending_crop().is_some() || editor.is_cropped() {
        crop(ui, editor, state);
    }
}

fn color(ui: &mut Ui, editor: &mut Editor) {
    let style = editor.style_mut();
    let [r, g, b, a] = style.color;
    let mut picked = Color32::from_rgba_unmultiplied(r, g, b, a);
    ui.label(t("editor.color"));
    if color_picker::color_edit_button_srgba(ui, &mut picked, color_picker::Alpha::Opaque).changed()
    {
        style.color = picked.to_srgba_unmultiplied();
        style.fill = style.fill.map(|_| style.color);
    }
}

fn fill(ui: &mut Ui, editor: &mut Editor) {
    let style = editor.style_mut();
    let mut on = style.fill.is_some();
    if ui.checkbox(&mut on, t("editor.fill")).changed() {
        style.fill = on.then_some(style.color);
    }
}

fn crop(ui: &mut Ui, editor: &mut Editor, state: &EditorViewState) {
    let pending = editor.pending_crop().is_some();
    let apply = ui.add_enabled_ui(pending, |ui| {
        let apply = state
            .icons
            .button(ui, Icon::Apply, false, t("editor.apply_crop"));
        let discard = state
            .icons
            .button(ui, Icon::Discard, false, t("editor.cancel_crop"));
        (apply.clicked(), discard.clicked())
    });
    let (apply, discard) = apply.inner;
    let revert = ui
        .add_enabled_ui(editor.is_cropped(), |ui| {
            state
                .icons
                .button(ui, Icon::Revert, false, t("editor.revert_crop"))
                .clicked()
        })
        .inner;
    if apply {
        editor.apply_crop();
    }
    if discard {
        editor.cancel_crop();
    }
    if revert {
        editor.revert_crop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_tools_offer_color_and_width_and_only_shapes_offer_fill() {
        for tool in [
            Tool::Pen,
            Tool::Highlighter,
            Tool::Line,
            Tool::Arrow,
            Tool::Rect,
            Tool::Ellipse,
        ] {
            let options = options_for(tool);
            assert!(options.color && options.width, "{tool:?}");
            assert_eq!(
                options.fill,
                matches!(tool, Tool::Rect | Tool::Ellipse),
                "{tool:?}"
            );
        }
    }

    #[test]
    fn tools_without_style_show_no_style_controls() {
        for tool in [Tool::Select, Tool::Blur, Tool::Pixelate] {
            assert_eq!(options_for(tool), Options::default(), "{tool:?}");
        }
    }

    #[test]
    fn text_has_a_size_and_crop_has_its_buttons() {
        assert!(options_for(Tool::Text).text_size);
        assert!(options_for(Tool::Crop).crop);
        assert!(!options_for(Tool::Marker).width);
    }
}
