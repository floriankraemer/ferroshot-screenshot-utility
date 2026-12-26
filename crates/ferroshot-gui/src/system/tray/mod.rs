//! The tray icon. Windows and macOS use `tray-icon`; Linux speaks StatusNotifierItem through `ksni`,
//! which needs no GTK. Both report the same `TrayEvent`s.

#[cfg(any(windows, target_os = "macos"))]
mod desktop;
#[cfg(all(unix, not(target_os = "macos")))]
mod linux;

#[cfg(any(windows, target_os = "macos"))]
pub use desktop::Tray;
#[cfg(all(unix, not(target_os = "macos")))]
pub use linux::Tray;

use eframe::icon_data::from_png_bytes;
use egui::IconData;
use ferroshot_app::i18n::t;
use ferroshot_app::mode::ModeChoice;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// A click on the icon: show the window, or hide it when it is shown.
    Toggle,
    Open,
    Capture(ModeChoice),
    Record,
    PauseRecording,
    Quit,
}

/// The menu: one entry per capture mode, the recording controls, then open and quit. The labels are in the current language.
fn menu_entries() -> Vec<(TrayEvent, &'static str)> {
    let captures = ModeChoice::ALL
        .into_iter()
        .map(|choice| (TrayEvent::Capture(choice), t(choice.label_key())));
    let rest = [
        (TrayEvent::Record, t("tray.record")),
        (TrayEvent::PauseRecording, t("tray.pause")),
        (TrayEvent::Open, t("tray.open")),
        (TrayEvent::Quit, t("cmd.quit")),
    ];
    captures.chain(rest).collect()
}

fn icon() -> Option<IconData> {
    from_png_bytes(include_bytes!("../../../../../assets/icon.png"))
        .map_err(|err| log::warn!("tray icon is not readable: {err}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_lists_every_capture_mode_then_recording_open_and_quit() {
        let entries = menu_entries();
        assert_eq!(entries.len(), ModeChoice::ALL.len() + 4);
        assert_eq!(entries[0].0, TrayEvent::Capture(ModeChoice::FullScreen));
        assert_eq!(entries[entries.len() - 1].0, TrayEvent::Quit);
        assert!(entries.iter().all(|(_, label)| !label.contains('.')));
    }

    #[test]
    fn the_embedded_icon_decodes() {
        assert!(icon().is_some());
    }
}
