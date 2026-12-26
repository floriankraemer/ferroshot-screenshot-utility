//! What a recording reports, and the notice each report becomes.

use super::open::{OpenError, Opened};
use crate::i18n::{tn, tr};
use crate::workflow::Notice;
use ferroshot_record::{InputAccess, Permission, RecordError, Summary};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub enum RecordingEvent {
    Saved(Summary),
    /// The recording was called off before it began.
    Cancelled,
    StartFailed(RecordError),
    StopFailed(RecordError),
    /// The running recording broke; it is stopped and what was recorded is kept.
    Failed(RecordError),
    SoftwareEncoder,
    DeviceLost(String),
    /// Reported once per recording; the total is part of [`RecordingEvent::Saved`].
    DroppedFrames(u64),
    /// Effects the settings ask for need input events this session does not deliver.
    InputMissing(InputAccess),
    /// The pointer effects end; the recording goes on.
    PointerLost,
    KeysVisible(bool),
    Exported(PathBuf),
    ExportFailed(RecordError),
    ProjectKept(PathBuf, String),
    DevicesFailed(RecordError),
    /// The project of an earlier recording was read and can be exported.
    ProjectOpened(Opened),
    OpenFailed(OpenError),
}

/// On Linux the missing permission is read access to `/dev/input`, which clicks need as well as
/// keys. Elsewhere it only guards the keyboard.
pub const PERMISSION_COVERS_CLICKS: bool = cfg!(target_os = "linux");

pub fn error_message(err: &RecordError) -> String {
    match err {
        RecordError::Unsupported(why) => tr("record.error.unsupported", &[("reason", why)]),
        RecordError::PermissionDenied(what) => tr(permission_key(*what), &[]),
        RecordError::MissingPlugin(name) => tr("record.error.missing_plugin", &[("name", name)]),
        RecordError::NoEncoder => tr("record.error.no_encoder", &[]),
        RecordError::RegionTooSmall(side) => tr(
            "record.error.region_too_small",
            &[("size", &side.to_string())],
        ),
        RecordError::RegionSpansMonitors => tr("record.error.region_spans", &[]),
        RecordError::RegionOffScreen => tr("record.error.region_off_screen", &[]),
        RecordError::NoActiveWindow => tr("record.error.no_active_window", &[]),
        RecordError::ScreenChanged => tr("record.error.screen_changed", &[]),
        RecordError::WindowClosed => tr("record.error.window_closed", &[]),
        RecordError::NewerProject => tr("record.notice.open_too_new", &[]),
        RecordError::DeviceLost(device) => tr("record.error.device_lost", &[("name", device)]),
        RecordError::Io(why) => tr("record.error.io", &[("reason", why)]),
        RecordError::Backend(why) => tr("record.error.backend", &[("reason", why)]),
    }
}

fn permission_key(what: Permission) -> &'static str {
    match what {
        Permission::ScreenRecording => "record.error.permission_screen",
        Permission::Microphone => "record.error.permission_microphone",
        Permission::ScreenShare => "record.error.permission_share",
    }
}

fn failed(key: &'static str, err: &RecordError) -> Notice {
    Notice::error(tr(key, &[("reason", &error_message(err))]))
}

fn in_folder(mut notice: Notice, file: &Path) -> Notice {
    notice.folder = file.parent().map(Path::to_path_buf);
    notice
}

fn saved(summary: &Summary) -> Notice {
    let path = summary.path.to_string_lossy();
    let mut text = tr("record.notice.saved", &[("path", &path)]);
    if summary.dropped > 0 {
        text.push(' ');
        text.push_str(&tn("record.notice.dropped", summary.dropped, &[]));
    }
    in_folder(Notice::info(text), &summary.path)
}

fn input_missing(access: InputAccess) -> Option<Notice> {
    let key = match access {
        InputAccess::Available => return None,
        InputAccess::NeedsPermission if PERMISSION_COVERS_CLICKS => "record.notice.input_group",
        InputAccess::NeedsPermission => "record.notice.input_permission",
        InputAccess::NeedsOptIn => "record.notice.input_opt_in",
        InputAccess::Unavailable => "record.notice.input_unavailable",
    };
    Some(Notice::error(tr(key, &[])))
}

fn open_failed(error: &OpenError) -> Notice {
    match error {
        OpenError::NoVideo(video) => {
            let path = video.to_string_lossy();
            Notice::error(tr("record.notice.open_no_video", &[("path", &path)]))
        }
        OpenError::TooNew => Notice::error(tr("record.notice.open_too_new", &[])),
        OpenError::Unreadable(err) => failed("record.notice.open_failed", err),
    }
}

impl RecordingEvent {
    pub fn notice(&self) -> Option<Notice> {
        let notice = match self {
            Self::Saved(summary) => saved(summary),
            Self::Cancelled => Notice::info(tr("record.notice.cancelled", &[])),
            Self::StartFailed(err) => failed("record.notice.start_failed", err),
            Self::StopFailed(err) => failed("record.notice.stop_failed", err),
            Self::Failed(err) => failed("record.notice.failed", err),
            Self::SoftwareEncoder => Notice::info(tr("record.notice.software_encoder", &[])),
            Self::DeviceLost(name) => {
                Notice::error(tr("record.notice.device_lost", &[("name", name)]))
            }
            Self::DroppedFrames(count) => Notice::error(tn("record.notice.dropped", *count, &[])),
            Self::InputMissing(access) => return input_missing(*access),
            Self::PointerLost => Notice::error(tr("record.notice.pointer_lost", &[])),
            Self::KeysVisible(true) => Notice::info(tr("record.notice.keys_shown", &[])),
            Self::KeysVisible(false) => Notice::info(tr("record.notice.keys_hidden", &[])),
            Self::Exported(path) => {
                let text = tr(
                    "record.notice.exported",
                    &[("path", &path.to_string_lossy())],
                );
                in_folder(Notice::info(text), path)
            }
            Self::ExportFailed(err) => failed("record.notice.export_failed", err),
            Self::ProjectKept(path, why) => Notice::error(tr(
                "record.notice.project_kept",
                &[("path", &path.to_string_lossy()), ("reason", why)],
            )),
            Self::DevicesFailed(err) => failed("record.notice.devices_failed", err),
            Self::ProjectOpened(_) => return None,
            Self::OpenFailed(error) => open_failed(error),
        };
        Some(notice)
    }
}
