//! The `[recording]` table of the settings file.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const DEFAULT_TEMPLATE: &str = "Recording_%Y%M%D_%H%m%S";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectsMode {
    /// Effects are drawn into the video while recording.
    #[default]
    BurnedIn,
    /// The video stays clean; events go into a project file next to it.
    SeparateLayer,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyFilter {
    /// Keys pressed together with Ctrl, Alt or the system key, and non-text keys.
    #[default]
    ShortcutsOnly,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    TopLeft,
    TopCentre,
    TopRight,
    BottomLeft,
    #[default]
    BottomCentre,
    BottomRight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyStyle {
    #[default]
    Dark,
    Light,
    Outline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackLayout {
    /// Exactly one audio track with everything in it.
    #[default]
    Mixed,
    PerDevice,
}

/// An opaque colour, stored as `#RRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb(pub [u8; 3]);

impl TryFrom<String> for Rgb {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let error = || format!("expected a colour like #FFD400, got {text:?}");
        let digits = text
            .strip_prefix('#')
            .filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(error)?;
        let value = u32::from_str_radix(digits, 16).map_err(|_| error())?;
        let [_, r, g, b] = value.to_be_bytes();
        Ok(Self([r, g, b]))
    }
}

impl From<Rgb> for String {
    fn from(Rgb([r, g, b]): Rgb) -> Self {
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

/// Pointer highlight and click feedback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorEffects {
    pub highlight: bool,
    pub colour: Rgb,
    /// Percent.
    pub opacity: u32,
    /// Pixels at scale 1.
    pub radius: u32,
    pub click_animation: bool,
    pub click_colour: Rgb,
    pub click_sound: bool,
    /// Percent.
    pub click_volume: u32,
}

impl Default for CursorEffects {
    fn default() -> Self {
        Self {
            highlight: true,
            colour: Rgb([0xFF, 0xD4, 0x00]),
            opacity: 40,
            radius: 28,
            click_animation: true,
            click_colour: Rgb([0xFF, 0x8C, 0x00]),
            click_sound: false,
            click_volume: 60,
        }
    }
}

/// Pressed keys drawn as keycaps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyOverlay {
    pub show: bool,
    pub filter: KeyFilter,
    pub anchor: Anchor,
    /// Distance from the frame edges, pixels at scale 1.
    pub margin: u32,
    /// Keycap height, pixels at scale 1.
    pub size: u32,
    pub style: KeyStyle,
    /// Percent.
    pub opacity: u32,
    pub display_ms: u32,
}

impl Default for KeyOverlay {
    fn default() -> Self {
        Self {
            show: false,
            filter: KeyFilter::default(),
            anchor: Anchor::default(),
            margin: 32,
            size: 40,
            style: KeyStyle::default(),
            opacity: 90,
            display_ms: 1500,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSource {
    /// Device id as the recorder reports it.
    pub id: String,
    /// Percent.
    pub volume: u32,
}

impl Default for AudioSource {
    fn default() -> Self {
        Self {
            id: String::new(),
            volume: 100,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// Recorded devices; none means no device audio.
    pub devices: Vec<AudioSource>,
    pub track_layout: TrackLayout,
    pub separate_click_track: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordingSettings {
    pub save_dir: PathBuf,
    /// See [`crate::naming::render_template`].
    pub filename_template: String,
    /// 30 or 60.
    pub fps: u32,
    pub effects_mode: EffectsMode,
    pub cursor: CursorEffects,
    pub keys: KeyOverlay,
    pub audio: AudioSettings,
    /// Opt-in for reading `/dev/input` on Wayland, which exposes every keystroke to this user's
    /// programs.
    pub wayland_input_access: bool,
    /// Record the screen or window picked last on Wayland instead of asking each time.
    pub wayland_remember_screen: bool,
}

impl Default for RecordingSettings {
    fn default() -> Self {
        Self {
            save_dir: default_save_dir(),
            filename_template: DEFAULT_TEMPLATE.into(),
            fps: 60,
            effects_mode: EffectsMode::default(),
            cursor: CursorEffects::default(),
            keys: KeyOverlay::default(),
            audio: AudioSettings::default(),
            wayland_input_access: false,
            wayland_remember_screen: true,
        }
    }
}

impl RecordingSettings {
    /// Keeps every value inside the range the recorder can handle.
    pub fn validate(&mut self) {
        if self.save_dir.as_os_str().is_empty() {
            self.save_dir = default_save_dir();
        }
        if self.filename_template.trim().is_empty() {
            self.filename_template = DEFAULT_TEMPLATE.into();
        }
        self.fps = if self.fps <= 45 { 30 } else { 60 };
        self.cursor.validate();
        self.keys.validate();
        self.audio.validate();
    }
}

impl CursorEffects {
    fn validate(&mut self) {
        self.opacity = self.opacity.min(100);
        self.radius = self.radius.clamp(8, 200);
        self.click_volume = self.click_volume.min(100);
    }
}

impl KeyOverlay {
    fn validate(&mut self) {
        self.margin = self.margin.min(1000);
        self.size = self.size.clamp(16, 200);
        self.opacity = self.opacity.clamp(10, 100);
        self.display_ms = self.display_ms.clamp(200, 10_000);
    }
}

impl AudioSettings {
    /// Drops entries without an id and repeated devices.
    fn validate(&mut self) {
        let mut seen = std::collections::BTreeSet::new();
        self.devices
            .retain(|d| !d.id.is_empty() && seen.insert(d.id.clone()));
        for device in &mut self.devices {
            device.volume = device.volume.min(100);
        }
    }
}

/// The videos folder, else the home directory, else the current one.
fn default_save_dir() -> PathBuf {
    dirs::video_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn settings_with_devices_survive_a_toml_round_trip() {
        let mut settings = Settings::default();
        settings.recording.audio.devices.push(AudioSource {
            id: "mic".into(),
            volume: 80,
        });
        settings.recording.cursor.colour = Rgb([1, 2, 3]);
        let text = toml::to_string(&settings).unwrap();
        assert!(text.contains("#010203"));
        assert_eq!(Settings::from_toml_lenient(&text), settings);
    }

    #[test]
    fn a_bad_value_does_not_reset_the_rest_of_the_table() {
        let text = "[recording]\nfps = 30\neffects_mode = \"nope\"\n\
                    [recording.cursor]\ncolour = \"yellow\"\nradius = 50\n\
                    [recording.keys]\nshow = true\nanchor = 7\n";
        let recording = Settings::from_toml_lenient(text).recording;
        assert_eq!(recording.fps, 30);
        assert_eq!(recording.effects_mode, EffectsMode::BurnedIn);
        assert_eq!(recording.cursor.colour, CursorEffects::default().colour);
        assert_eq!(recording.cursor.radius, 50);
        assert!(recording.keys.show);
        assert_eq!(recording.keys.anchor, Anchor::BottomCentre);
    }

    #[test]
    fn a_table_replaced_by_a_value_keeps_the_defaults() {
        let settings = Settings::from_toml_lenient("recording = 1\nquality = 50");
        assert_eq!(settings.recording, RecordingSettings::default());
        assert_eq!(settings.quality, 50);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let text = "[recording]\nfps = 144\nfilename_template = \" \"\n\
                    [recording.cursor]\nopacity = 500\n\
                    [recording.keys]\nsize = 1\n\
                    [recording.audio]\ndevices = [{ id = \"a\", volume = 900 }, { id = \"a\" }, {}]\n";
        let recording = Settings::from_toml_lenient(text).recording;
        assert_eq!(recording.fps, 60);
        assert_eq!(recording.filename_template, DEFAULT_TEMPLATE);
        assert_eq!(recording.cursor.opacity, 100);
        assert_eq!(recording.keys.size, 16);
        let only = AudioSource {
            id: "a".into(),
            volume: 100,
        };
        assert_eq!(recording.audio.devices, [only]);
    }
}
