use crate::capture::{CaptureMode, CaptureOptions};
use crate::encode::ImageFormat;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterCapture {
    #[default]
    OpenEditor,
    Save,
    CopyToClipboard,
    SaveAndCopy,
}

/// Stored as `settings.toml`; keys missing from the file keep their default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub save_dir: PathBuf,
    /// See [`crate::naming::render_template`].
    pub filename_template: String,
    pub format: ImageFormat,
    pub quality: u8,
    pub after_capture: AfterCapture,
    pub default_mode: CaptureMode,
    pub delay_ms: u32,
    pub include_pointer: bool,
    pub include_decorations: bool,
    pub include_shadow: bool,
    /// Theme id: a built-in name or the file stem of a user theme.
    pub theme: String,
    /// Language code of `sc_app::i18n::Language`; `system` follows the OS.
    pub language: String,
    /// Command id to shortcut text such as `ctrl+shift+s`. An empty text unbinds the command.
    pub keymap: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        let options = CaptureOptions::default();
        Self {
            save_dir: default_save_dir(),
            filename_template: "Screenshot_%Y%M%D_%H%m%S".into(),
            format: ImageFormat::Png,
            quality: 90,
            after_capture: AfterCapture::default(),
            default_mode: CaptureMode::FullScreen,
            delay_ms: options.delay_ms,
            include_pointer: options.include_pointer,
            include_decorations: options.include_decorations,
            include_shadow: options.include_shadow,
            theme: "dark".into(),
            language: "system".into(),
            keymap: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn capture_options(&self) -> CaptureOptions {
        CaptureOptions {
            include_pointer: self.include_pointer,
            include_decorations: self.include_decorations,
            include_shadow: self.include_shadow,
            delay_ms: self.delay_ms,
        }
    }
}

fn default_save_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(
            || PathBuf::from("."),
            |home| PathBuf::from(home).join("Pictures"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_survive_a_toml_round_trip() {
        let settings = Settings::default();
        let text = toml::to_string(&settings).unwrap();
        assert_eq!(toml::from_str::<Settings>(&text).unwrap(), settings);
    }

    #[test]
    fn missing_keys_keep_their_defaults() {
        let settings: Settings = toml::from_str("quality = 50").unwrap();
        assert_eq!(settings.quality, 50);
        assert_eq!(settings.format, ImageFormat::Png);
    }
}
