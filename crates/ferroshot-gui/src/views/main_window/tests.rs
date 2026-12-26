use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

fn harness(targets: Targets) -> Harness<'static, Vec<Action>> {
    Harness::new_ui_state(
        move |ui, raised: &mut Vec<Action>| raised.extend(buttons(ui, targets)),
        Vec::new(),
    )
}

const NOTHING: Targets = Targets {
    capture: false,
    saved_file: false,
};

#[test]
fn without_a_capture_only_new_and_settings_work() {
    let harness = harness(NOTHING);
    for (_, key, enabled, _) in entries(NOTHING) {
        let node = harness.get_by_label(t(key));
        assert_eq!(!node.accesskit_node().is_disabled(), enabled, "{key}");
    }
}

#[test]
fn file_actions_wait_for_a_saved_file() {
    let captured = Targets {
        capture: true,
        saved_file: false,
    };
    let harness = harness(captured);
    assert!(
        !harness
            .get_by_label(t("cmd.save"))
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        harness
            .get_by_label(t("cmd.copy_path"))
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn a_click_raises_the_matching_action() {
    let ready = Targets {
        capture: true,
        saved_file: true,
    };
    let mut harness = harness(ready);
    harness.get_by_label(t("cmd.open_with")).click();
    harness.run();
    assert_eq!(harness.state(), &vec![Action::OpenWith]);
}

#[test]
fn every_button_is_an_icon_with_a_translated_label() {
    for (_, key, _, _) in entries(NOTHING) {
        assert_ne!(t(key), key);
    }
}

#[test]
fn a_narrow_window_moves_whole_buttons_to_the_next_line() {
    let mut harness = harness(NOTHING);
    harness.set_size(egui::vec2(300.0, 600.0));
    harness.run();
    let height = |key| harness.get_by_label(t(key)).rect().height();
    let single_line = height("cmd.save");
    for (_, key, _, _) in entries(NOTHING) {
        assert_eq!(height(key), single_line, "{key}");
        assert!(
            harness.get_by_label(t(key)).rect().right() <= 300.0,
            "{key}"
        );
    }
}
