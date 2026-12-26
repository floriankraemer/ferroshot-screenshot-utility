use super::recording::opt_in;
use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use ferroshot_app::i18n::tr;
use ferroshot_record::{AudioDevice, AudioKind, Capabilities, InputAccess};

type State = (SettingsView, Vec<Action>);

fn harness() -> Harness<'static, State> {
    let view = SettingsView::new(Settings::default(), true);
    Harness::new_ui_state(
        |ui, (view, raised): &mut State| raised.extend(view.content(ui)),
        (view, Vec::new()),
    )
}

fn open(harness: &mut Harness<'static, State>, tab: Tab) {
    harness.get_by_label(tab.label()).click();
    harness.run();
}

#[test]
fn a_checkbox_changes_the_draft_and_applies_once() {
    let mut harness = harness();
    harness.get_by_label(t("general.remember_mode")).click();
    harness.run();
    let (view, raised) = harness.state();
    assert!(!view.settings().remember_mode);
    assert_eq!(raised, &vec![Action::ApplySettings]);
}

#[test]
fn nothing_is_applied_without_a_change() {
    let mut harness = harness();
    harness.run();
    assert!(harness.state().1.is_empty());
}

#[test]
fn the_save_tab_asks_for_a_folder_and_previews_the_file_name() {
    let mut harness = harness();
    open(&mut harness, Tab::Save);
    assert!(harness.query_by_label_contains("Screenshot_").is_some());
    harness.get_by_label(t("save.choose_folder")).click();
    harness.run();
    assert_eq!(harness.state().1, vec![Action::PickSaveFolder]);
}

fn disabled(harness: &Harness<'static, State>, label: &str) -> bool {
    harness
        .get_all_by_label(label)
        .all(|node| node.accesskit_node().is_disabled())
}

#[test]
fn the_quality_slider_is_only_for_lossy_formats() {
    let mut harness = harness();
    open(&mut harness, Tab::Save);
    assert!(disabled(&harness, t("settings.quality")));
    harness.state_mut().0.draft.format = ferroshot_core::encode::ImageFormat::Jpeg;
    harness.run();
    assert!(!disabled(&harness, t("settings.quality")));
}

#[test]
fn a_picked_folder_becomes_the_save_folder() {
    let mut harness = harness();
    harness.state_mut().0.set_save_dir("/pictures".into());
    harness.run();
    assert_eq!(
        harness.state().0.settings().save_dir,
        PathBuf::from("/pictures")
    );
    assert_eq!(harness.state().1, vec![Action::ApplySettings]);
}

#[test]
fn a_waiting_click_disables_the_delay() {
    let mut harness = harness();
    open(&mut harness, Tab::Capture);
    assert!(
        !harness
            .get_by_label(t("settings.delay"))
            .accesskit_node()
            .is_disabled()
    );
    harness.get_by_label(t("capture.on_click")).click();
    harness.run();
    assert!(
        harness
            .get_by_label(t("settings.delay"))
            .accesskit_node()
            .is_disabled()
    );
}

fn shortcut_field<'a>(
    harness: &'a Harness<'static, State>,
    title: &'a str,
) -> egui_kittest::Node<'a> {
    let fields = harness.get_all_by_label(title);
    let mut fields =
        fields.filter(|node| node.accesskit_node().role() == egui::accesskit::Role::TextInput);
    fields.next().expect("the shortcut has a text field")
}

fn type_shortcut(
    harness: &mut Harness<'static, State>,
    id: &'static str,
    title: &str,
    typed: &str,
) {
    let (start, last) = typed.split_at(typed.len() - 1);
    harness.state_mut().0.typed.insert(id, start.to_owned());
    harness.run();
    shortcut_field(harness, title).focus();
    harness.run();
    shortcut_field(harness, title).type_text(last);
    harness.run();
}

#[test]
fn a_conflicting_shortcut_is_reported_and_not_stored() {
    let mut harness = harness();
    open(&mut harness, Tab::Shortcuts);
    type_shortcut(&mut harness, "save", t("cmd.save"), "ctrl+z");
    assert!(harness.state().0.settings().keymap.is_empty());
    let message = tr(
        "hotkey.conflict",
        &[("key", "ctrl+z"), ("other", t("cmd.undo"))],
    );
    assert!(harness.query_by_label(&message).is_some());
}

#[test]
fn a_free_shortcut_is_stored_as_an_override() {
    let mut harness = harness();
    open(&mut harness, Tab::Shortcuts);
    type_shortcut(&mut harness, "save", t("cmd.save"), "ctrl+alt+s");
    let keymap = &harness.state().0.settings().keymap;
    assert_eq!(keymap.get("save").map(String::as_str), Some("ctrl+alt+s"));
    assert_eq!(harness.state().1, vec![Action::ApplySettings]);
}

#[test]
fn the_shortcut_hint_for_wayland_shows_only_when_hotkeys_are_unavailable() {
    let mut view = SettingsView::new(Settings::default(), false);
    view.tab = Tab::Shortcuts;
    let harness = Harness::new_ui_state(
        |ui, view: &mut SettingsView| {
            view.content(ui);
        },
        view,
    );
    assert!(harness.query_by_label(t("shortcut.wayland")).is_some());
    let mut supported = harness_with_tab(Tab::Shortcuts);
    supported.run();
    assert!(supported.query_by_label(t("shortcut.wayland")).is_none());
}

fn harness_with_tab(tab: Tab) -> Harness<'static, State> {
    let mut harness = harness();
    harness.state_mut().0.tab = tab;
    harness
}

#[test]
fn language_and_theme_are_stored_as_ids() {
    let mut view = SettingsView::new(Settings::default(), true);
    view.draft.theme = "light".into();
    view.draft.language = "de".into();
    view.tab = Tab::Appearance;
    let harness = Harness::new_ui_state(
        |ui, view: &mut SettingsView| {
            view.content(ui);
        },
        view,
    );
    assert_eq!(harness.state().settings().theme, "light");
    assert_eq!(harness.state().settings().language, "de");
}

fn search(harness: &mut Harness<'static, State>, text: &str) {
    let field = harness
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .next()
        .expect("the sidebar has a search field");
    field.focus();
    harness.run();
    harness
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .next()
        .unwrap()
        .type_text(text);
    harness.run();
}

#[test]
fn search_shows_matching_groups_from_every_tab() {
    let mut harness = harness();
    search(&mut harness, "pointer");
    assert!(
        harness
            .query_by_label(t("settings.include_pointer"))
            .is_some()
    );
    assert!(harness.query_by_label(t("general.remember_mode")).is_none());
    let heading = tr(
        "settings.search_group",
        &[
            ("category", Tab::Capture.label()),
            ("group", t("settings.group.content")),
        ],
    );
    assert!(harness.query_by_label(&heading).is_some());
}

#[test]
fn search_without_a_match_says_so() {
    let mut harness = harness();
    search(&mut harness, "zzzz");
    assert!(harness.query_by_label(t("settings.none")).is_some());
}

#[test]
fn every_group_is_found_by_its_title_and_has_catalog_text() {
    for group in registry::GROUPS {
        assert!(
            group.matches(&t(group.title).to_lowercase()),
            "{}",
            group.title
        );
        assert_ne!(t(group.title), group.title);
        for term in (group.terms)() {
            assert_ne!(t(term), term);
        }
    }
}

fn recording_harness(info: RecordingInfo) -> Harness<'static, State> {
    let mut harness = harness();
    harness.state_mut().0.set_recording_info(info);
    harness.state_mut().0.tab = Tab::Recording;
    harness.set_size(egui::vec2(760.0, 2600.0));
    harness.run_steps(3);
    harness
}

fn known(input_events: InputAccess) -> RecordingInfo {
    let devices = [AudioDevice {
        id: "mic".into(),
        name: "Desk mic".into(),
        kind: AudioKind::Microphone,
    }];
    RecordingInfo {
        capabilities: Some(Capabilities {
            hardware_encoder: false,
            window_target: true,
            input_events,
        }),
        devices: Some(devices.into()),
    }
}

#[test]
fn a_ticked_audio_device_is_recorded() {
    let mut harness = recording_harness(known(InputAccess::Available));
    let label = tr("record.settings.microphone", &[("name", "Desk mic")]);
    harness.get_by_label(&label).click();
    harness.run_steps(3);
    let devices = &harness.state().0.settings().recording.audio.devices;
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].id, "mic");
    assert!(harness.state().1.contains(&Action::ApplySettings));
}

#[test]
fn the_device_list_can_be_refreshed() {
    let mut harness = recording_harness(known(InputAccess::Available));
    harness.get_by_label(t("record.settings.refresh")).click();
    harness.run_steps(3);
    assert!(harness.state().1.contains(&Action::RefreshDevices));
}

#[test]
fn keys_need_the_opt_in_where_the_system_asks_for_it() {
    let harness = recording_harness(known(InputAccess::NeedsOptIn));
    assert!(disabled(&harness, t("record.settings.show_keys")));
    assert!(!disabled(&harness, t("record.settings.wayland_access")));
    assert!(
        harness
            .query_by_label(t("record.settings.privacy"))
            .is_some()
    );
    assert!(
        harness
            .query_by_label(t("record.settings.wayland_risk"))
            .is_some()
    );
    assert!(
        harness
            .query_by_label(t("record.settings.software_only"))
            .is_some()
    );
}

#[test]
fn the_opt_in_is_off_where_it_is_not_needed() {
    let harness = recording_harness(known(InputAccess::Available));
    assert!(!disabled(&harness, t("record.settings.show_keys")));
    assert!(disabled(&harness, t("record.settings.wayland_access")));
}

#[test]
fn a_missing_permission_leaves_the_click_effects_available() {
    let harness = recording_harness(known(InputAccess::NeedsPermission));
    assert!(!disabled(&harness, t("record.settings.click_sound")));
    assert!(!disabled(&harness, t("record.settings.click_animation")));
    let linux = cfg!(target_os = "linux");
    let note = if linux {
        t("record.settings.input_group")
    } else {
        t("record.settings.needs_permission")
    };
    assert!(harness.query_by_label(note).is_some());
    let access = t("record.settings.wayland_access");
    assert_eq!(disabled(&harness, access), !linux);
}

#[test]
fn the_opt_in_is_usable_where_wayland_still_lacks_the_permission() {
    let access = Some(InputAccess::NeedsPermission);
    let missing = (true, Some("record.settings.input_group"));
    assert_eq!(opt_in(access, false, true), missing);
    assert_eq!(opt_in(access, true, true), missing);
    let not_needed = (false, Some("record.settings.opt_in_not_needed"));
    assert_eq!(opt_in(access, false, false), not_needed);
    let available = Some(InputAccess::Available);
    assert_eq!(opt_in(available, false, true), not_needed);
    assert_eq!(opt_in(available, true, true), (true, None));
}

fn system_devices(names: &[&str]) -> RecordingInfo {
    let devices: Vec<AudioDevice> = names
        .iter()
        .map(|name| AudioDevice {
            id: (*name).into(),
            name: (*name).into(),
            kind: AudioKind::System,
        })
        .collect();
    RecordingInfo {
        devices: Some(devices.into()),
        ..known(InputAccess::Available)
    }
}

#[test]
fn a_single_system_device_is_named_by_the_catalog() {
    let harness = recording_harness(system_devices(&["Backend name"]));
    let label = t("record.settings.system_audio_only");
    assert!(harness.query_by_label(label).is_some());
}

#[test]
fn several_system_devices_keep_their_names_apart() {
    let harness = recording_harness(system_devices(&["Speakers", "Headset"]));
    for name in ["Speakers", "Headset"] {
        let label = tr("record.settings.system_audio", &[("name", name)]);
        assert!(harness.query_by_label(&label).is_some());
    }
}
