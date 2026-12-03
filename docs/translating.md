# Translating

Catalogs are TOML files in `crates/ferroshot-app/locales/`, embedded at build time.
English is the source and the fallback.
Available: `en`, `de`, `es`, `fr`, `uk`, `pl`, `zh-CN`, `ja`.

To fix a text, edit the value in the catalog of that language.
To add a language:

1. Copy `en.toml` to a new file named after the language, for example `pt.toml`.
2. Translate the values, keep the keys and the `{placeholders}`.
3. In `crates/ferroshot-app/src/i18n.rs`, add a variant to `Language` with its serde name and add it to `ALL`, `CATALOGS`, `code`, `native_name`, `source` and `from_tag`.
   Give it plural rules in `plural` and `plural_forms` if it needs more than `one` and `other`.
4. Run `cargo test -p ferroshot-app every_catalog_matches`.
   It reports missing keys, unknown keys, changed placeholders and missing plural forms.

Plural texts use the CLDR suffixes `.one`, `.few`, `.many` and `.other`, and receive the count as `{n}`.
A language with CJK text also needs a font that has the glyphs; see `Language::cjk` and `fonts.rs`.
