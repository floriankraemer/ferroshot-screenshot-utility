//! Themes are TOML files in `themes/`, embedded at build time. A theme is a base (dark or light) plus a palette.

use eframe::egui::{
    self, Color32, Context, CornerRadius, FontId, Stroke, TextStyle, Theme as SystemTheme, Visuals,
};
use ferroshot_app::i18n::t;
use serde::{Deserialize, Deserializer, de};
use std::sync::OnceLock;

pub const DEFAULT_THEME: &str = "dark";
/// Settings id that follows the operating system's light or dark mode.
pub const SYSTEM: &str = "system";
const SYSTEM_LIGHT: &str = "light";

/// Pairs each id with its embedded `themes/<id>.toml`.
macro_rules! builtin_themes {
    ($($id:literal),* $(,)?) => {
        &[$(($id, include_str!(concat!("../themes/", $id, ".toml")))),*]
    };
}

const BUILTIN: &[(&str, &str)] = builtin_themes![
    "dark",
    "light",
    "nord-dark",
    "nord-light",
    "solarized-dark",
    "solarized-light",
    "dracula",
    "gruvbox-dark",
    "gruvbox-light",
    "high-contrast",
    "vscode-dark",
    "vscode-light",
    "one-dark",
    "one-light",
    "github-dark",
    "github-light",
    "monokai",
    "tokyo-night",
    "catppuccin-mocha",
    "catppuccin-latte",
    "night-owl",
    "cobalt2",
    "synthwave-84",
    "palenight",
    "ayu-mirage",
    "rose-pine",
    "rose-pine-dawn",
    "everforest-dark",
    "kanagawa",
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
    pub panel_hi: Color32,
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
    #[serde(deserialize_with = "hex")]
    pub faint: Color32,
    #[serde(deserialize_with = "hex")]
    pub separator: Color32,
    #[serde(deserialize_with = "hex")]
    pub selection_bg: Color32,
    #[serde(deserialize_with = "hex")]
    pub selection_text: Color32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct ThemeFile {
    name: String,
    base: Base,
    #[serde(flatten)]
    palette: Palette,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub id: String,
    pub name: String,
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
        name: file.name,
        base: file.base,
        palette: file.palette,
    })
}

/// Every built-in theme, parsed once.
fn all() -> &'static [Theme] {
    static THEMES: OnceLock<Vec<Theme>> = OnceLock::new();
    THEMES.get_or_init(|| {
        BUILTIN
            .iter()
            .map(|(id, text)| parse(id, text).expect("built-in theme is valid"))
            .collect()
    })
}

/// The built-in theme with `id`, or the default theme when there is none.
pub fn find(id: &str) -> Theme {
    let themes = all();
    themes
        .iter()
        .find(|theme| theme.id == id)
        .or_else(|| themes.iter().find(|theme| theme.id == DEFAULT_THEME))
        .expect("the default theme is built in")
        .clone()
}

/// The theme for a settings id. `system` is dark when the system does not say.
pub fn resolve(id: &str, system: Option<SystemTheme>) -> Theme {
    if id != SYSTEM {
        return find(id);
    }
    find(match system {
        Some(SystemTheme::Light) => SYSTEM_LIGHT,
        _ => DEFAULT_THEME,
    })
}

/// Every id the settings offer with its display name: `system` first, then the built-in themes.
pub fn choices() -> Vec<(&'static str, String)> {
    let system = (SYSTEM, t("appearance.theme_system").to_owned());
    let themes = BUILTIN.iter().map(|(id, _)| (*id, display_name(id)));
    std::iter::once(system).chain(themes).collect()
}

/// Display name of a built-in theme id: translated for dark and light, the file's `name` otherwise.
fn display_name(id: &str) -> String {
    match id {
        "dark" => t("appearance.theme_dark").to_owned(),
        "light" => t("appearance.theme_light").to_owned(),
        _ => find(id).name,
    }
}

/// Text color for a fill painted in the accent color (primary buttons).
pub fn on_accent(visuals: &Visuals) -> Color32 {
    let accent = visuals.selection.stroke.color;
    let text = visuals.text_color();
    ink_on(accent, visuals.extreme_bg_color, text)
}

/// Whichever of the theme's text, its background, black and white contrasts most with `fill`.
fn ink_on(fill: Color32, bg: Color32, text: Color32) -> Color32 {
    [bg, text, Color32::BLACK, Color32::WHITE]
        .into_iter()
        .max_by(|a, b| contrast(fill, *a).total_cmp(&contrast(fill, *b)))
        .unwrap_or(text)
}

fn luminance(c: Color32) -> f64 {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// WCAG contrast ratio of two colors.
fn contrast(a: Color32, b: Color32) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// egui's oranges are hard to read on light panels and on the lighter dark ones.
const LIGHT_WARNING: Color32 = Color32::from_rgb(0x9A, 0x34, 0x12);
const DARK_WARNING: Color32 = Color32::from_rgb(0xFF, 0xB4, 0x54);

fn set_text_styles(style: &mut egui::Style) {
    let sizes = [
        (TextStyle::Small, 11.0),
        (TextStyle::Body, 13.5),
        (TextStyle::Button, 13.5),
        (TextStyle::Heading, 16.0),
    ];
    for (text_style, size) in sizes {
        style
            .text_styles
            .insert(text_style, FontId::proportional(size));
    }
}

fn set_visuals(visuals: &mut Visuals, p: &Palette) {
    visuals.panel_fill = p.panel;
    visuals.window_fill = p.panel;
    visuals.extreme_bg_color = p.bg;
    visuals.faint_bg_color = p.faint;
    visuals.override_text_color = Some(p.text);
    visuals.weak_text_color = Some(p.dim);
    visuals.hyperlink_color = p.accent;
    visuals.error_fg_color = p.error;
    visuals.selection.bg_fill = p.selection_bg;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
    set_widgets(&mut visuals.widgets, p);
}

fn set_widgets(widgets: &mut egui::style::Widgets, p: &Palette) {
    let radius = CornerRadius::same(6);
    for w in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        w.corner_radius = radius;
    }
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.separator);
    widgets.inactive.weak_bg_fill = p.panel_hi;
    widgets.inactive.bg_fill = p.panel_hi;
    widgets.hovered.weak_bg_fill = p.border;
    widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    widgets.active.weak_bg_fill = p.border;
    widgets.open.weak_bg_fill = p.border;
}

pub fn apply(ctx: &Context, theme: &Theme) {
    let (kind, base) = match theme.base {
        Base::Light => (SystemTheme::Light, Visuals::light()),
        Base::Dark => (SystemTheme::Dark, Visuals::dark()),
    };
    let mut style = (*ctx.style_of(kind)).clone();
    set_text_styles(&mut style);
    style.spacing.button_padding = egui::vec2(12.0, 4.0);
    style.visuals = base;
    set_visuals(&mut style.visuals, &theme.palette);
    style.visuals.warn_fg_color = match theme.base {
        Base::Light => LIGHT_WARNING,
        Base::Dark => DARK_WARNING,
    };
    ctx.set_theme(kind);
    ctx.set_style_of(kind, style);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_themes_parse_with_the_matching_base() {
        assert_eq!(find("dark").base, Base::Dark);
        assert_eq!(find("light").base, Base::Light);
        assert_eq!(find("nord-light").base, Base::Light);
    }

    #[test]
    fn built_in_ids_are_unique_and_include_default() {
        let mut ids: Vec<_> = BUILTIN.iter().map(|(id, _)| *id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), BUILTIN.len());
        assert!(ids.contains(&DEFAULT_THEME));
        assert!(ids.contains(&SYSTEM_LIGHT));
    }

    #[test]
    fn every_theme_file_is_built_in() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/themes");
        let files = std::fs::read_dir(dir).unwrap().count();
        assert_eq!(files, BUILTIN.len());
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
        assert_eq!(
            resolve("nord-dark", Some(SystemTheme::Light)).id,
            "nord-dark"
        );
    }

    #[test]
    fn choices_start_with_system_and_name_every_theme() {
        let choices = choices();
        assert_eq!(choices.len(), BUILTIN.len() + 1);
        assert_eq!(choices[0].0, SYSTEM);
        assert!(choices.iter().all(|(_, name)| !name.is_empty()));
    }

    #[test]
    fn built_in_themes_are_readable() {
        for theme in all() {
            let p = theme.palette;
            let id = &theme.id;
            assert!(contrast(p.text, p.bg) >= 4.5, "{id} text/bg");
            assert!(contrast(p.text, p.panel) >= 4.5, "{id} text/panel");
            assert!(contrast(p.dim, p.bg) >= 3.0, "{id} dim/bg");
            assert!(
                contrast(p.selection_text, p.selection_bg) >= 4.5,
                "{id} selection"
            );
            let ink = ink_on(p.accent, p.bg, p.text);
            assert!(contrast(ink, p.accent) >= 4.5, "{id} primary button");
        }
    }

    #[test]
    fn warnings_are_readable_in_every_theme() {
        let ctx = Context::default();
        for theme in all() {
            apply(&ctx, theme);
            let visuals = ctx.global_style().visuals.clone();
            let ratio = contrast(visuals.warn_fg_color, visuals.panel_fill);
            assert!(ratio >= 4.5, "{} warning {ratio}", theme.id);
        }
    }

    #[test]
    fn a_malformed_color_is_an_error() {
        assert!(parse("x", &BUILTIN[0].1.replace("#38BDF8", "blue")).is_err());
    }
}
