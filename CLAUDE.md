# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

CI (`.github/workflows/test.yml`, also called by the release workflows) runs on Linux, Windows and macOS: fmt check, clippy with `-D warnings`, tests, then a release `ferroshot` smoke run. Separate Linux jobs run the coupling gate and the dependency audit.

```
make check                    # cargo fmt --check + clippy -D warnings + tests + coupling + audit (host)
make coupling                 # cargo-coupling gate per crate (cargo install --locked cargo-coupling)
make audit                    # RustSec advisories for Cargo.lock (cargo install --locked cargo-audit)
make mutants ARGS="-p ferroshot-core"   # mutation tests, manual, not in CI (cargo install --locked cargo-mutants)
cargo test --workspace
cargo test -p ferroshot-app every_catalog_matches   # one test by name filter
cargo clippy --workspace --all-targets -- -D warnings
make gui                      # release build + run egui app (binary `ferroshot-gui`)
make cli ARGS="--version"     # console binary `ferroshot`
make test-container           # fmt/clippy/tests in Linux Docker image under Xvfb
make coverage                 # cargo-llvm-cov, fails under 85% lines (ferroshot-gui excluded)
```

Rust edition 2024, MSRV 1.100. Release profile is fat LTO, 1 codegen unit, `panic = "abort"`.
Linux and Windows release artifacts are built in Docker (`make build-linux`, `make build-windows`); macOS needs a Mac host.

## Architecture

Six-crate workspace with strict layering; dependencies point downward only. Ferroshot is a function-wise clone of KDE Spectacle.

- `ferroshot-core`: domain, no UI.
  - `geometry.rs`: `Point`, `Size`, `Rect` (pixel rectangle, build from drag corners with `Rect::from_corners`), `Monitor`.
  - `capture/`: `CaptureBackend` trait, `CaptureMode`, `CaptureOptions`, `Capture`, `default_backend()`. `sys/{linux,windows,macos}.rs` are the per-OS backends; `sys/mock.rs` is the deterministic `MockBackend` for tests.
  - `annotate/`: `Shape`, `Stroke`, `Document` (shapes, undo/redo, render, crop) in image pixel coordinates.
  - `naming.rs` (file name templates), `encode.rs` (PNG, JPEG, WebP, BMP), `settings.rs` (`Settings`, serde, every field defaulted).
- `ferroshot-record`: screen recording, no UI, depends on `ferroshot-core` only.
  - `RecorderBackend` and `Recording` traits; `sys/{linux,windows,macos}` are the per-OS recorders, `sys/mock.rs` is for tests. The Linux one is behind the `gstreamer` feature.
  - Shared pure code: `effects/` (sprites for halo, ripples, keycaps), `audio/` (mixer), `timeline.rs`, `project/` (layer-mode file), `mp4/` (writer, Windows).
- `ferroshot-app`: UI-agnostic application layer. `recording.rs` is the recording state machine. `Session` is the capture state machine (`State`), `ClipboardSink` is the port the GUI implements, `i18n` holds the catalogs. No egui dependency.
- `ferroshot-gui`: egui/eframe presentation only; "renders state and forwards input; holds no logic". Binary `ferroshot-gui`.
  - The content of every window and dialog is padded with `views::CONTENT_PADDING`; never use another value.
  - Views (`views/*`) raise `Action`s (`action.rs`); `App` (`app.rs`) executes them against `Session`.
  - `command.rs` maps named `Command`s to default shortcuts plus the user `[keymap]` from `settings.toml`; the resolved `Keymap` is rebuilt on settings change, not per frame.
  - Themes are TOML files in `crates/ferroshot-gui/themes/`. `build.rs` embeds git hash (`FERROSHOT_GIT_HASH`) and build date (`FERROSHOT_BUILD_DATE`/`SOURCE_DATE_EPOCH`) and the Windows exe icon.
- `ferroshot-cli`: console app, binary `ferroshot`.
- `icon-theme`: embedded Material icon theme packed from `third_party/material-icon-theme`.

## Code quality

- Follow SOLID and Clean Code: small functions with one responsibility, at most 2 levels of control-flow nesting inside a function body, early returns over nested branches.
- CI enforces it. Complexity: clippy `excessive_nesting` (4, counting `impl`/`fn` blocks), `cognitive_complexity` (15), `too_many_lines` (80), `too_many_arguments` (7), configured in workspace `Cargo.toml` + `clippy.toml`. Coupling: `make coupling` (cargo-coupling per crate) fails on any circular module dependency or grade below C.
- Fix findings by restructuring, never by raising thresholds or adding `#[allow]` (only generated code is exempt).

## i18n rules

- Never put a user-facing string literal in `ferroshot-gui`. Use `t("key")`, `tr("key", &[("name", v)])` or `tn("key", count, &[])` from `ferroshot_app::i18n`.
- Catalogs are `crates/ferroshot-app/locales/{en,de,es,fr,uk,pl,zh-CN,ja}.toml`, embedded at compile time. English is the source and fallback.
- Add every new key to all eight catalogs; test `every_catalog_matches_english` fails on missing/unknown keys, placeholder mismatch or missing plural forms (CLDR suffixes `.one/.few/.many/.other`, count passed as `{n}`).
- New language steps are in `docs/translating.md`.

## Misc

- Release: bump workspace `version` in `Cargo.toml`, commit, tag `vX.Y.Z[-pre]`; `release.yml` rejects a non-semver or mismatched tag, runs tests, builds via `build.yml` (smoke-tested, version stamped), and creates a **draft** release with `SHA256SUMS` for you to edit and publish.
- Every push to `master` rebuilds the rolling `latest` pre-release (`latest.yml`). Commits and PR titles follow Conventional Commits; the types pick the next version.
- Icons: Material icon theme first; anything it lacks uses Lucide (ISC), vendored in `third_party/lucide/` with attribution. Never draw glyphs by hand or use text arrows.
- More detail in `docs/`.
