//! Themes are TOML files in `themes/`; the built-ins are embedded. A theme is a base (dark or light) plus a palette.

use eframe::egui::{Color32, Context, Theme as SystemTheme, Visuals};
use serde::{Deserialize, Deserializer, de};

pub const DEFAULT_THEME: &str = "dark";
/// Settings id that follows the operating system's light or dark mode.
pub const SYSTEM: &str = "system";
/// Every id the settings offer.
pub const CHOICES: [&str; 3] = [SYSTEM, "dark", "light"];

const BUILTIN: [(&str, &str); 2] = [
    ("dark", include_str!("../themes/dark.toml")),
    ("light", include_str!("../themes/light.toml")),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Base {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Palette {
    #[serde(deserialize_with = "hex")]
    pub bg: Color32,
    #[serde(deserialize_with = "hex")]
    pub panel: Color32,
    #[serde(deserialize_with = "hex")]
    pub border: Color32,
    #[serde(deserialize_with = "hex")]
    pub text: Color32,
    #[serde(deserialize_with = "hex")]
    pub dim: Color32,
    #[serde(deserialize_with = "hex")]
    pub accent: Color32,
    #[serde(deserialize_with = "hex")]
    pub error: Color32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct ThemeFile {
    base: Base,
    #[serde(flatten)]
    palette: Palette,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub id: String,
    pub base: Base,
    pub palette: Palette,
}

fn hex<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Color32, D::Error> {
    let text = String::deserialize(deserializer)?;
    parse_hex(&text).ok_or_else(|| de::Error::custom(format!("invalid color {text}")))
}

fn parse_hex(text: &str) -> Option<Color32> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let rgb = u32::from_str_radix(digits, 16).ok()?;
    Some(Color32::from_rgb(
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
    ))
}

pub fn parse(id: &str, text: &str) -> Result<Theme, toml::de::Error> {
    let file: ThemeFile = toml::from_str(text)?;
    Ok(Theme {
        id: id.to_owned(),
        base: file.base,
        palette: file.palette,
    })
}

fn builtin(id: &str) -> Option<(&'static str, &'static str)> {
    BUILTIN.iter().find(|(name, _)| *name == id).copied()
}

/// The built-in theme with `id`, or the default theme when there is none.
pub fn find(id: &str) -> Theme {
    let (id, text) = builtin(id)
        .or_else(|| builtin(DEFAULT_THEME))
        .expect("the default theme is built in");
    parse(id, text).expect("built-in theme is valid")
}

/// The theme for a settings id. `system` is dark when the system does not say.
pub fn resolve(id: &str, system: Option<SystemTheme>) -> Theme {
    if id != SYSTEM {
        return find(id);
    }
    find(match system {
        Some(SystemTheme::Light) => "light",
        _ => DEFAULT_THEME,
    })
}

/// Catalog key of the name of a theme id.
pub fn label_key(id: &str) -> &'static str {
    match id {
        "dark" => "appearance.theme_dark",
        "light" => "appearance.theme_light",
        _ => "appearance.theme_system",
    }
}

pub fn apply(ctx: &Context, theme: &Theme) {
    let p = &theme.palette;
    let mut visuals = match theme.base {
        Base::Dark => Visuals::dark(),
        Base::Light => Visuals::light(),
    };
    visuals.panel_fill = p.panel;
    visuals.window_fill = p.panel;
    visuals.extreme_bg_color = p.bg;
    visuals.window_stroke.color = p.border;
    visuals.override_text_color = Some(p.text);
    visuals.weak_text_color = Some(p.dim);
    visuals.hyperlink_color = p.accent;
    visuals.selection.bg_fill = p.accent;
    visuals.error_fg_color = p.error;
    ctx.set_visuals(visuals);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_themes_parse_with_the_matching_base() {
        assert_eq!(find("dark").base, Base::Dark);
        assert_eq!(find("light").base, Base::Light);
    }

    #[test]
    fn an_unknown_theme_falls_back_to_the_default() {
        assert_eq!(find("missing").id, DEFAULT_THEME);
    }

    #[test]
    fn system_follows_the_os_and_defaults_to_dark() {
        assert_eq!(resolve(SYSTEM, Some(SystemTheme::Light)).id, "light");
        assert_eq!(resolve(SYSTEM, Some(SystemTheme::Dark)).id, "dark");
        assert_eq!(resolve(SYSTEM, None).id, DEFAULT_THEME);
        assert_eq!(resolve("light", Some(SystemTheme::Dark)).id, "light");
    }

    #[test]
    fn every_choice_has_a_label() {
        for id in CHOICES {
            assert_ne!(ferroshot_app::i18n::t(label_key(id)), label_key(id));
        }
    }

    #[test]
    fn a_malformed_color_is_an_error() {
        assert!(parse("x", &BUILTIN[0].1.replace("#38BDF8", "blue")).is_err());
    }
}
