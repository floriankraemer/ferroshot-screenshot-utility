//! Translated texts for notifications about outcomes and errors.

use crate::hotkey::{Conflict, HotkeyError, KeymapIssue, RegisterFailure};
use crate::i18n::tr;
use crate::output::{Outcome, OutputError};
use crate::session::SessionEvent;
use ferroshot_core::capture::CaptureError;
use ferroshot_core::encode::EncodeError;
use std::path::Path;

/// Escapes the three characters that start markup, so captured text such as a window title or a path
/// cannot be read as tags in a notification body.
pub fn escape_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl Outcome {
    pub fn message(&self) -> String {
        match self {
            Self::Saved(path) => tr("notice.saved", &[("path", &shown(path))]),
            Self::ImageCopied => tr("notice.copied_image", &[]),
            Self::PathCopied(path) => tr("notice.copied_path", &[("path", &shown(path))]),
            Self::FolderOpened(dir) => tr("notice.folder_opened", &[("path", &shown(dir))]),
            Self::OpenedWith { file, app } => tr(
                "notice.opened_with",
                &[("file", &shown(file)), ("app", app)],
            ),
            Self::EditorRequested => tr("notice.editor_opened", &[]),
        }
    }
}

impl OutputError {
    pub fn message(&self) -> String {
        match self {
            Self::Encode(err) => encode_message(err),
            Self::Clipboard(err) => tr("error.clipboard", &[("reason", &err.0)]),
            Self::Io(err) => tr("error.io", &[("reason", &err.to_string())]),
            Self::Launch(why) => tr("error.launch", &[("reason", why)]),
        }
    }
}

fn encode_message(err: &EncodeError) -> String {
    match err {
        EncodeError::Io(err) => tr("error.encode_io", &[("reason", &err.to_string())]),
        EncodeError::Image(why) => tr("error.encode_image", &[("reason", why)]),
        EncodeError::Unsupported(format) => tr(
            "error.encode_unsupported",
            &[("format", format.extension())],
        ),
    }
}

impl HotkeyError {
    pub fn message(&self) -> String {
        match self {
            Self::Empty => tr("hotkey.empty", &[]),
            Self::NoKey => tr("hotkey.no_key", &[]),
            Self::MultipleKeys => tr("hotkey.multiple_keys", &[]),
            Self::DuplicateModifier(name) => tr("hotkey.duplicate_modifier", &[("name", name)]),
            Self::UnknownKey(key) => tr("hotkey.unknown_key", &[("key", key)]),
        }
    }
}

impl Conflict {
    pub fn message(&self) -> String {
        let key = self.hotkey.to_string();
        tr("hotkey.conflict", &[("key", &key), ("other", &self.first)])
    }
}

impl KeymapIssue {
    pub fn message(&self) -> String {
        match self {
            Self::Invalid(err) => err.message(),
            Self::Conflict(conflict) => conflict.message(),
        }
    }
}

impl RegisterFailure {
    pub fn message(&self) -> String {
        let key = self.hotkey.to_string();
        tr(
            "hotkey.register_failed",
            &[("key", &key), ("reason", &self.reason)],
        )
    }
}

pub fn capture_error_message(err: &CaptureError) -> String {
    match err {
        CaptureError::Unsupported => tr("error.unsupported", &[]),
        CaptureError::NoSuchMonitor(id) => tr("error.no_monitor", &[("id", &id.to_string())]),
        CaptureError::NoWindow => tr("error.no_window", &[]),
        CaptureError::InvalidRegion(_) => tr("error.invalid_region", &[]),
        CaptureError::PermissionDenied(why) => tr("error.permission_denied", &[("reason", why)]),
        CaptureError::Backend(why) => tr("error.backend", &[("reason", why)]),
    }
}

impl SessionEvent {
    pub fn message(&self) -> String {
        match self {
            Self::Captured { width, height } => tr(
                "notice.captured",
                &[("w", &width.to_string()), ("h", &height.to_string())],
            ),
            Self::Failed(err) => tr(
                "notice.capture_failed",
                &[("reason", &capture_error_message(err))],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::ClipboardError;

    #[test]
    fn markup_characters_are_escaped_and_ampersands_only_once() {
        assert_eq!(
            escape_markup("<b>a & b</b>"),
            "&lt;b&gt;a &amp; b&lt;/b&gt;"
        );
        assert_eq!(escape_markup("plain ü"), "plain ü");
        assert_eq!(escape_markup("&lt;"), "&amp;lt;");
    }

    #[test]
    fn outcomes_and_errors_resolve_to_real_texts() {
        let texts = [
            Outcome::Saved("/a.png".into()).message(),
            Outcome::ImageCopied.message(),
            Outcome::PathCopied("/a.png".into()).message(),
            Outcome::FolderOpened("/".into()).message(),
            Outcome::OpenedWith {
                file: "/a.png".into(),
                app: "gimp".into(),
            }
            .message(),
            Outcome::EditorRequested.message(),
            OutputError::Clipboard(ClipboardError("x".into())).message(),
            OutputError::Launch("x".into()).message(),
            OutputError::Io(std::io::Error::other("x")).message(),
            OutputError::Encode(EncodeError::Image("x".into())).message(),
            OutputError::Encode(EncodeError::Unsupported(
                ferroshot_core::encode::ImageFormat::WebP,
            ))
            .message(),
            OutputError::Encode(EncodeError::Io(std::io::Error::other("x"))).message(),
            SessionEvent::Captured {
                width: 3,
                height: 4,
            }
            .message(),
            SessionEvent::Failed(CaptureError::NoWindow).message(),
            HotkeyError::Empty.message(),
            HotkeyError::NoKey.message(),
            HotkeyError::MultipleKeys.message(),
            HotkeyError::DuplicateModifier("Ctrl").message(),
            HotkeyError::UnknownKey("x".into()).message(),
            Conflict {
                hotkey: "ctrl+a".parse().unwrap(),
                first: "a".into(),
                second: "b".into(),
            }
            .message(),
            KeymapIssue::Invalid(HotkeyError::Empty).message(),
            RegisterFailure {
                id: "a".into(),
                hotkey: "ctrl+a".parse().unwrap(),
                reason: "taken".into(),
            }
            .message(),
            capture_error_message(&CaptureError::Unsupported),
            capture_error_message(&CaptureError::NoSuchMonitor(2)),
            capture_error_message(&CaptureError::PermissionDenied("x".into())),
            capture_error_message(&CaptureError::Backend("x".into())),
            capture_error_message(&CaptureError::InvalidRegion(Default::default())),
        ];
        for text in texts {
            assert!(
                !text.contains('{') && !text.starts_with("notice.") && !text.starts_with("error."),
                "{text}"
            );
        }
    }
}
