//! Fonts for scripts the fonts bundled with egui lack. Nothing is bundled to keep the binary small:
//! the glyphs come from the fonts the system has, and are missing glyphs are shown as boxes when it has none.

use egui::{Context, FontData, FontDefinitions};
use ferroshot_app::i18n::Language;
use fontdb::{Database, Family, Query};
use std::sync::{Arc, OnceLock};

const FALLBACK: &str = "cjk";

/// System fonts with Simplified Chinese glyphs on Linux, Windows and macOS, best first.
const SIMPLIFIED_CHINESE: &[&str] = &[
    "Noto Sans CJK SC",
    "Noto Sans SC",
    "Source Han Sans SC",
    "WenQuanYi Micro Hei",
    "WenQuanYi Zen Hei",
    "Droid Sans Fallback",
    "Microsoft YaHei",
    "SimSun",
    "PingFang SC",
    "Hiragino Sans GB",
    "Heiti SC",
];

/// System fonts with Japanese glyphs on Linux, Windows and macOS, best first.
const JAPANESE: &[&str] = &[
    "Noto Sans CJK JP",
    "Noto Sans JP",
    "Source Han Sans JP",
    "IPAexGothic",
    "IPAGothic",
    "TakaoPGothic",
    "VL Gothic",
    "Yu Gothic UI",
    "Yu Gothic",
    "Meiryo",
    "MS Gothic",
    "Hiragino Sans",
    "Hiragino Kaku Gothic ProN",
    "Droid Sans Fallback",
];

fn families(language: Language) -> &'static [&'static str] {
    match language {
        Language::Ja => JAPANESE,
        _ => SIMPLIFIED_CHINESE,
    }
}

/// Replaces the fonts of `ctx` with the defaults, plus a system font for the CJK `language` as last resort.
/// Does nothing visible when the system has no such font.
pub fn apply(ctx: &Context, cjk: Option<Language>) {
    let mut fonts = FontDefinitions::default();
    if let Some(language) = cjk {
        add_fallback(&mut fonts, cjk_font(language).as_ref());
    }
    ctx.set_fonts(fonts);
}

fn add_fallback(fonts: &mut FontDefinitions, font: Option<&Arc<FontData>>) {
    let Some(font) = font else {
        log::warn!("the language needs CJK glyphs but no system font has them");
        return;
    };
    fonts.font_data.insert(FALLBACK.to_owned(), font.clone());
    for family in fonts.families.values_mut() {
        family.push(FALLBACK.to_owned());
    }
}

/// Scanning the installed fonts is slow, so it happens once; the first installed family of the list wins.
fn cjk_font(language: Language) -> Option<Arc<FontData>> {
    static DATABASE: OnceLock<Database> = OnceLock::new();
    let database = DATABASE.get_or_init(|| {
        let mut database = Database::new();
        database.load_system_fonts();
        database
    });
    families(language)
        .iter()
        .find_map(|family| load(database, family))
        .map(Arc::new)
}

fn load(database: &Database, family: &str) -> Option<FontData> {
    let query = Query {
        families: &[Family::Name(family)],
        ..Query::default()
    };
    let id = database.query(&query)?;
    database.with_face_data(id, |data, index| {
        let mut font = FontData::from_owned(data.to_vec());
        font.index = index;
        font
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_found_font_becomes_the_last_resort_of_every_family() {
        let mut fonts = FontDefinitions::default();
        let font = Arc::new(FontData::from_static(&[0]));
        add_fallback(&mut fonts, Some(&font));
        assert!(fonts.font_data.contains_key(FALLBACK));
        for (family, names) in &fonts.families {
            assert_eq!(
                names.last().map(String::as_str),
                Some(FALLBACK),
                "{family:?}"
            );
        }
    }

    #[test]
    fn without_a_system_font_the_definitions_stay_as_they_were() {
        let mut fonts = FontDefinitions::default();
        add_fallback(&mut fonts, None);
        assert!(!fonts.font_data.contains_key(FALLBACK));
        assert!(
            fonts
                .families
                .values()
                .all(|names| !names.iter().any(|n| n == FALLBACK))
        );
    }
}
