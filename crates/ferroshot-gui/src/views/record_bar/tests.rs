use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

fn model(state: RecordingState) -> Model {
    Model {
        state,
        recordable: true,
        elapsed: Duration::from_secs(65),
        remaining: Duration::from_millis(2500),
        keys_visible: Some(true),
        export_progress: 0.4,
        exportable: false,
    }
}

fn harness(model: Model) -> Harness<'static, Vec<Action>> {
    Harness::new_ui_state(
        move |ui, raised: &mut Vec<Action>| show(ui, &model, raised),
        Vec::new(),
    )
}

#[test]
fn the_idle_row_starts_a_recording() {
    let mut harness = harness(model(RecordingState::Idle));
    harness.get_by_label(t("record.record")).click();
    harness.run();
    assert_eq!(harness.state(), &vec![Action::Record(RecordAction::Toggle)]);
}

#[test]
fn a_window_that_cannot_be_recorded_disables_the_button() {
    let harness = harness(Model {
        recordable: false,
        ..model(RecordingState::Idle)
    });
    let button = harness.get_by_label(t("record.record"));
    assert!(button.accesskit_node().is_disabled());
}

#[test]
fn a_paused_recording_shows_the_time_and_can_be_resumed() {
    let mut harness = harness(model(RecordingState::Paused));
    let status = tr("record.paused", &[("time", "01:05")]);
    assert!(harness.query_by_label(&status).is_some());
    harness.get_by_label(t("record.resume")).click();
    harness.run();
    assert_eq!(
        harness.state(),
        &vec![Action::Record(RecordAction::TogglePause)]
    );
}

#[test]
fn a_countdown_shows_the_seconds_left() {
    let harness = harness(model(RecordingState::CountingDown));
    let text = tn("record.starts_in", 3, &[]);
    assert!(harness.query_by_label(&text).is_some());
}

#[test]
fn hours_appear_only_when_there_are_any() {
    assert_eq!(clock_text(Duration::from_secs(5)), "00:05");
    assert_eq!(clock_text(Duration::from_secs(3725)), "1:02:05");
}

#[test]
fn an_earlier_recording_project_can_be_opened_while_idle() {
    let mut harness = harness(model(RecordingState::Idle));
    harness.get_by_label(t("record.open_project")).click();
    harness.run();
    assert_eq!(harness.state(), &vec![Action::Export(ExportAction::Browse)]);
}
