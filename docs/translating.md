# Translating

Catalogs are TOML files in `crates/sc-app/locales/`, embedded at build time.
English is the source and the fallback.

1. Copy `en.toml` to a new file named after the language, for example `pt.toml`.
2. Translate the values, keep the keys and the `{placeholders}`.
3. Add the language to `Language` in `crates/sc-app/src/i18n.rs`.
4. Run `cargo test -p sc-app every_catalog_matches`.
   It reports missing keys, unknown keys, changed placeholders and missing plural forms.

Plural texts use the CLDR suffixes `.one`, `.few`, `.many` and `.other`, and receive the count as `{n}`.
