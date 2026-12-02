//! Operating system notifications. On desktops that report clicks, clicking one opens the folder of the file.

use ferroshot_app::i18n::t;
use ferroshot_app::workflow::Notice;
use notify_rust::Notification;
use std::path::PathBuf;

pub fn send(notice: &Notice) {
    let mut notification = Notification::new();
    notification
        .summary(t("app.name"))
        .body(&body(&notice.text));
    let folder = notice.folder.clone();
    std::thread::spawn(move || deliver(notification, folder));
}

/// Freedesktop notification servers read the body as markup; the other platforms show it as plain text.
#[cfg(all(unix, not(target_os = "macos")))]
fn body(text: &str) -> String {
    ferroshot_app::notice::escape_markup(text)
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn body(text: &str) -> String {
    text.to_owned()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn deliver(mut notification: Notification, folder: Option<PathBuf>) {
    use ferroshot_app::output::{Launcher, SystemLauncher};
    const OPEN: &str = "default";
    if folder.is_some() {
        notification.action(OPEN, t("cmd.open_folder"));
    }
    match notification.show() {
        Ok(handle) => handle.wait_for_action(|action| {
            let Some(dir) = folder.filter(|_| action == OPEN) else {
                return;
            };
            if let Err(err) = SystemLauncher.open_folder(&dir) {
                log::warn!("cannot open {}: {err}", dir.display());
            }
        }),
        Err(err) => log::warn!("cannot show a notification: {err}"),
    }
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn deliver(notification: Notification, _folder: Option<PathBuf>) {
    if let Err(err) = notification.show() {
        log::warn!("cannot show a notification: {err}");
    }
}

#[cfg(all(test, unix, not(target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn a_window_title_cannot_inject_markup_into_the_body() {
        assert_eq!(
            body("Saved <b>x</b> & y"),
            "Saved &lt;b&gt;x&lt;/b&gt; &amp; y"
        );
    }
}
