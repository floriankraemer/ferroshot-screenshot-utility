use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

type State = (ExportView, Vec<Action>);

fn harness(progress: Option<f32>) -> Harness<'static, State> {
    let view = ExportView::new("a.mp4".into(), "a.project".into(), Default::default());
    Harness::new_ui_state(
        move |ui, (view, raised): &mut State| raised.extend(view.content(ui, progress)),
        (view, Vec::new()),
    )
}

#[test]
fn the_project_is_kept_unless_the_user_ticks_the_box() {
    let mut harness = harness(None);
    assert!(!harness.state().0.delete_project);
    harness
        .get_by_label(t("record.export.delete_project"))
        .click();
    harness.run_steps(2);
    assert!(harness.state().0.delete_project);
    harness.get_by_label(t("record.export.export")).click();
    harness.run_steps(2);
    assert_eq!(harness.state().1, vec![Action::Export(ExportAction::Start)]);
}

#[test]
fn a_running_export_cannot_be_started_again() {
    let harness = harness(Some(0.5));
    let export = harness.get_by_label(t("record.export.export"));
    assert!(export.accesskit_node().is_disabled());
}
