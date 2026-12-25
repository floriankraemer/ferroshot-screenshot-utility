pub mod recording;

use crate::capture::{CaptureMode, CaptureOptions};
use crate::encode::{ImageFormat, write_atomic};
use recording::RecordingSettings;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

pub const MAX_DELAY_MS: u32 = 60_000;
const APP_DIR: &str = "ferroshot";
const FILE_NAME: &str = "settings.toml";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterCapture {
    #[default]
    OpenEditor,
    Save,
    CopyToClipboard,
    SaveAndCopy,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnLaunch {
    #[default]
    ShowWindow,
    TakeScreenshot,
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
    pub on_launch: OnLaunch,
    /// Whether the mode picked in the main window becomes `default_mode`.
    pub remember_mode: bool,
    /// Close the application once a capture was saved or copied.
    pub quit_after_output: bool,
    /// Wait for a mouse click instead of the `delay_ms` countdown.
    pub capture_on_click: bool,
    /// Theme id: a built-in name or the file stem of a user theme.
    pub theme: String,
    /// Language code of `ferroshot_app::i18n::Language`; `system` follows the OS.
    pub language: String,
    /// Command id to shortcut text such as `ctrl+shift+s`. An empty text unbinds the command.
    pub keymap: BTreeMap<String, String>,
    pub recording: RecordingSettings,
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
            on_launch: OnLaunch::default(),
            remember_mode: true,
            quit_after_output: false,
            capture_on_click: false,
            theme: "dark".into(),
            language: "system".into(),
            keymap: BTreeMap::new(),
            recording: RecordingSettings::default(),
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

impl Settings {
    /// Keeps every value inside the range the rest of the app can handle.
    pub fn validate(&mut self) {
        let defaults = Self::default();
        self.quality = self.quality.clamp(1, 100);
        self.delay_ms = self.delay_ms.min(MAX_DELAY_MS);
        if self.filename_template.trim().is_empty() {
            self.filename_template = defaults.filename_template;
        }
        if self.save_dir.as_os_str().is_empty() {
            self.save_dir = defaults.save_dir;
        }
        self.recording.validate();
    }

    /// Parses settings text. Fields that are missing or have the wrong type fall back to their default
    /// while the valid fields, also those of nested tables, are kept; text that is not TOML at all
    /// yields the defaults.
    pub fn from_toml_lenient(text: &str) -> Self {
        let Ok(file) = text.parse::<toml::Table>() else {
            return Self::default();
        };
        let mut merged = default_table();
        for (path, value) in leaves(clamp_integers(file), &default_table()) {
            let mut candidate = merged.clone();
            insert_at(&mut candidate, &path, value);
            if candidate.clone().try_into::<Self>().is_ok() {
                merged = candidate;
            }
        }
        let mut settings = merged.try_into().unwrap_or_default();
        Settings::validate(&mut settings);
        settings
    }

    /// Loads from `path`; a missing or unreadable file gives the defaults.
    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|text| Self::from_toml_lenient(&text))
            .unwrap_or_default()
    }

    /// Validates and atomically writes to `path`, creating the parent directory.
    pub fn save_to(&self, path: &Path) -> Result<(), SettingsError> {
        let mut valid = self.clone();
        valid.validate();
        let text =
            toml::to_string_pretty(&valid).map_err(|e| SettingsError::Serialize(e.to_string()))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_atomic(path, text.as_bytes())?;
        Ok(())
    }

    pub fn load() -> Self {
        config_path()
            .map(|p| Self::load_from(&p))
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), SettingsError> {
        let path = config_path().ok_or(SettingsError::NoConfigDir)?;
        self.save_to(&path)
    }
}

fn clamp_integers(mut file: toml::Table) -> toml::Table {
    for (key, max) in [("quality", 100), ("delay_ms", i64::from(MAX_DELAY_MS))] {
        if let Some(toml::Value::Integer(n)) = file.get_mut(key) {
            *n = (*n).clamp(0, max);
        }
    }
    file
}

/// The values of `file` with their key paths, descending only where `defaults` has a table too.
fn leaves(file: toml::Table, defaults: &toml::Table) -> Vec<(Vec<String>, toml::Value)> {
    let mut found = Vec::new();
    for (key, value) in file {
        match (value, defaults.get(&key)) {
            (toml::Value::Table(inner), Some(toml::Value::Table(known))) => {
                let nested = leaves(inner, known).into_iter();
                found.extend(nested.map(|(path, v)| (prefixed(&key, path), v)));
            }
            (value, _) => found.push((vec![key], value)),
        }
    }
    found
}

fn prefixed(key: &str, mut path: Vec<String>) -> Vec<String> {
    path.insert(0, key.to_owned());
    path
}

fn insert_at(table: &mut toml::Table, path: &[String], value: toml::Value) {
    let Some((key, rest)) = path.split_first() else {
        return;
    };
    if rest.is_empty() {
        table.insert(key.clone(), value);
    } else if let Some(toml::Value::Table(inner)) = table.get_mut(key) {
        insert_at(inner, rest, value);
    }
}

fn default_table() -> toml::Table {
    toml::Table::try_from(Settings::default()).unwrap_or_default()
}

/// `<config dir>/ferroshot/settings.toml` of the current OS, if it has a config dir.
pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join(APP_DIR).join(FILE_NAME))
}

#[derive(Debug)]
pub enum SettingsError {
    NoConfigDir,
    Serialize(String),
    Io(std::io::Error),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoConfigDir => write!(f, "this system has no configuration directory"),
            Self::Serialize(why) => write!(f, "cannot serialize the settings: {why}"),
            Self::Io(err) => write!(f, "cannot write the settings: {err}"),
        }
    }
}

impl std::error::Error for SettingsError {}

impl From<std::io::Error> for SettingsError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

/// `Pictures/Screenshots` when it exists, else `Pictures`, else the home directory, else the current one.
fn default_save_dir() -> PathBuf {
    let Some(pictures) = dirs::picture_dir() else {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    };
    let screenshots = pictures.join("Screenshots");
    if screenshots.is_dir() {
        screenshots
    } else {
        pictures
    }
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

    #[test]
    fn invalid_field_falls_back_without_losing_valid_ones() {
        let text = "quality = \"high\"\nformat = \"bmp\"\ndelay_ms = 250\nunknown = 1";
        let settings = Settings::from_toml_lenient(text);
        assert_eq!(settings.quality, Settings::default().quality);
        assert_eq!(settings.format, ImageFormat::Bmp);
        assert_eq!(settings.delay_ms, 250);
    }

    #[test]
    fn garbage_file_gives_defaults() {
        assert_eq!(
            Settings::from_toml_lenient("not [toml"),
            Settings::default()
        );
    }

    #[test]
    fn validation_clamps_ranges_and_restores_empty_values() {
        let mut settings = Settings {
            quality: 0,
            delay_ms: u32::MAX,
            filename_template: "  ".into(),
            save_dir: PathBuf::new(),
            ..Settings::default()
        };
        settings.validate();
        assert_eq!(settings.quality, 1);
        assert_eq!(settings.delay_ms, MAX_DELAY_MS);
        assert_eq!(
            settings.filename_template,
            Settings::default().filename_template
        );
        assert!(!settings.save_dir.as_os_str().is_empty());
        let loaded = Settings::from_toml_lenient("quality = 500");
        assert_eq!(loaded.quality, 100);
    }

    #[test]
    fn save_and_load_round_trip_through_a_new_directory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join(FILE_NAME);
        let mut settings = Settings {
            theme: "light".into(),
            ..Settings::default()
        };
        settings.keymap.insert("capture".into(), "ctrl+p".into());
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), settings);
    }

    #[test]
    fn missing_file_loads_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Settings::load_from(&dir.path().join("none.toml")),
            Settings::default()
        );
    }

    #[test]
    fn config_path_ends_with_app_file() {
        if let Some(path) = config_path() {
            assert!(path.ends_with("ferroshot/settings.toml"));
        }
    }
}
