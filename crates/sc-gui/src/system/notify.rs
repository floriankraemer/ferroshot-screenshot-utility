//! Operating system notifications. On desktops that report clicks, clicking one opens the folder of the file.

use notify_rust::Notification;
use sc_app::i18n::t;
use sc_app::workflow::Notice;
use std::path::PathBuf;

pub fn send(notice: &Notice) {
    let mut notification = Notification::new();
    notification.summary(t("app.name")).body(&notice.text);
    let folder = notice.folder.clone();
    std::thread::spawn(move || deliver(notification, folder));
}

#[cfg(all(unix, not(target_os = "macos")))]
fn deliver(mut notification: Notification, folder: Option<PathBuf>) {
    use sc_app::output::{Launcher, SystemLauncher};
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
