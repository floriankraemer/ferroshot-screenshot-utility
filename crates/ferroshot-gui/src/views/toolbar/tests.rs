use super::*;
use crate::views::record_bar;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use ferroshot_app::recording::{RecordChoice, RecordingState};

fn options() -> Options {
    Options {
        delay_secs: 2,
        on_click: false,
        pointer: false,
        decorations: true,
        shadow: false,
        quit_after: false,
    }
}

fn harness(options: Options) -> Harness<'static, Vec<Action>> {
    let mut model = Model {
        mode: ModeChoice::FullScreen,
        options,
        record: record_bar::Model {
            state: RecordingState::Idle,
            choice: RecordChoice::default(),
            monitors: Vec::new(),
            window_target: true,
            elapsed: Default::default(),
            remaining: Default::default(),
            keys_visible: None,
            export_progress: 0.0,
            exportable: false,
        },
    };
    Harness::new_ui_state(
        move |ui, raised: &mut Vec<Action>| {
            model.options = options;
            raised.extend(show(ui, &model));
        },
        Vec::new(),
    )
}

#[test]
fn the_big_button_asks_for_a_screenshot() {
    let mut harness = harness(options());
    harness.get_by_label(t("capture.take_new")).click();
    harness.run();
    assert_eq!(harness.state(), &vec![Action::TakeScreenshot]);
}

#[test]
fn a_checkbox_reports_the_changed_options() {
    let mut harness = harness(options());
    harness.get_by_label(t("settings.include_pointer")).click();
    harness.run();
    let expected = Options {
        pointer: true,
        ..options()
    };
    assert_eq!(harness.state(), &vec![Action::SetOptions(expected)]);
}

#[test]
fn on_click_switches_the_delay_off() {
    let waiting = Options {
        on_click: true,
        ..options()
    };
    let harness = harness(waiting);
    assert!(
        harness
            .get_by_label(t("settings.delay"))
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn every_mode_is_offered() {
    let mut harness = harness(options());
    harness.get_by_label(t("mode.title")).click();
    harness.run();
    for choice in ModeChoice::ALL {
        assert!(harness.query_by_label(t(choice.label_key())).is_some());
    }
}
